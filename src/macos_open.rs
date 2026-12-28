//! macOS "Open With" / double-click handling.
//!
//! Finder does not pass opened files as command-line arguments; it sends a
//! `kAEOpenDocuments` Apple Event, which eframe/winit ignores. We register an
//! `NSAppleEventManager` handler that queues the received paths; `App::ui`
//! drains the queue each frame (respecting the unsaved-changes guard). The
//! handler also requests a repaint so opening a file while Nufolio is idle in
//! the background still loads it. The bundle must additionally declare the
//! EPUB document type in `Info.plist` (see `scripts/build-universal.sh`),
//! otherwise LaunchServices refuses the open before any event is sent.

use eframe::egui;
use objc2::{
    define_class, ffi, msg_send, rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, Imp, Sel},
    sel, AnyThread,
};
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSObject,
    NSString,
};
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

// FourCC codes from AEDataModel.h / AEEvents.h.
const K_CORE_EVENT_CLASS: u32 = 0x6165_7674; // 'aevt'
const K_AE_OPEN_DOCUMENTS: u32 = 0x6f64_6f63; // 'odoc'
const KEY_DIRECT_OBJECT: u32 = 0x2d2d_2d2d; // '----'

static PENDING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static REPAINT_CTX: OnceLock<egui::Context> = OnceLock::new();

/// Paths received from Finder since the last call.
pub fn take_pending() -> Vec<PathBuf> {
    PENDING
        .lock()
        .map(|mut queue| std::mem::take(&mut *queue))
        .unwrap_or_default()
}

/// Remember the egui context so the Apple Event handler can wake the UI.
pub fn set_repaint_ctx(ctx: egui::Context) {
    let _ = REPAINT_CTX.set(ctx);
}

fn queue_path(path: PathBuf) {
    if let Ok(mut queue) = PENDING.lock() {
        queue.push(path);
    }
    if let Some(ctx) = REPAINT_CTX.get() {
        ctx.request_repaint();
    }
}

fn descriptor_path(descriptor: &NSAppleEventDescriptor) -> Option<PathBuf> {
    if let Some(url) = descriptor.fileURLValue() {
        if let Some(path) = url.path() {
            return Some(PathBuf::from(path.to_string()));
        }
    }
    descriptor
        .stringValue()
        .map(|value| PathBuf::from(value.to_string()))
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "NufolioOpenDocumentsHandler"]
    struct OpenDocumentsHandler;

    impl OpenDocumentsHandler {
        #[unsafe(method(willFinishLaunching:))]
        fn will_finish_launching(&self, _notification: &NSNotification) {
            // Cold launch: AppKit decides open-documents dispatch during
            // finishLaunching, before App::new runs. Re-register the Apple
            // Event handler now and give winit's delegate the
            // application:openFiles:/openFile: methods it lacks, so the
            // queued odoc event is claimed instead of showing
            // "cannot open files in the ... format".
            install_ae_handler();
            inject_delegate_open_methods();
        }

        #[unsafe(method(handleOpenDocuments:withReplyEvent:))]
        fn handle_open_documents(
            &self,
            event: &NSAppleEventDescriptor,
            _reply: &NSAppleEventDescriptor,
        ) {
            let Some(direct) = event.paramDescriptorForKeyword(KEY_DIRECT_OBJECT) else {
                return;
            };
            let count = direct.numberOfItems();
            if count == 0 {
                // Single file sent as a bare descriptor instead of a list.
                if let Some(path) = descriptor_path(&direct) {
                    queue_path(path);
                }
                return;
            }
            // Apple Event lists are 1-based.
            for index in 1..=count {
                if let Some(item) = direct.descriptorAtIndex(index) {
                    if let Some(path) = descriptor_path(&item) {
                        queue_path(path);
                    }
                }
            }
        }
    }
);

fn handler() -> &'static Retained<OpenDocumentsHandler> {
    static HANDLER: OnceLock<Retained<OpenDocumentsHandler>> = OnceLock::new();
    HANDLER.get_or_init(|| unsafe { msg_send![OpenDocumentsHandler::alloc(), init] })
}

fn install_ae_handler() {
    // SAFETY: the handler object lives for the whole process (OnceLock) and
    // implements `handleOpenDocuments:withReplyEvent:` with the signature
    // NSAppleEventManager expects.
    unsafe {
        NSAppleEventManager::sharedAppleEventManager()
            .setEventHandler_andSelector_forEventClass_andEventID(
                handler(),
                sel!(handleOpenDocuments:withReplyEvent:),
                K_CORE_EVENT_CLASS,
                K_AE_OPEN_DOCUMENTS,
            );
    }
}

/// `application:openFiles:` injected into winit's delegate class.
extern "C" fn delegate_open_files(
    _this: &AnyObject,
    _sel: Sel,
    _app: &AnyObject,
    filenames: &AnyObject,
) {
    // SAFETY: AppKit passes an NSArray<NSString*> of paths.
    unsafe {
        let count: usize = msg_send![filenames, count];
        for index in 0..count {
            let item: &NSString = msg_send![filenames, objectAtIndex: index];
            queue_path(PathBuf::from(item.to_string()));
        }
    }
}

/// `application:openFile:` injected into winit's delegate class.
extern "C" fn delegate_open_file(
    _this: &AnyObject,
    _sel: Sel,
    _app: &AnyObject,
    filename: &NSString,
) -> Bool {
    queue_path(PathBuf::from(filename.to_string()));
    Bool::YES
}

fn inject_delegate_open_methods() {
    let Some(class) = AnyClass::get(c"WinitApplicationDelegate") else {
        return;
    };
    // SAFETY: signatures match NSApplicationDelegate's optional
    // application:openFiles: (v@:@@) and application:openFile: (B@:@@);
    // class_addMethod is a no-op if the method already exists.
    unsafe {
        ffi::class_addMethod(
            class as *const AnyClass as *mut AnyClass,
            sel!(application:openFiles:),
            std::mem::transmute::<extern "C" fn(&AnyObject, Sel, &AnyObject, &AnyObject), Imp>(
                delegate_open_files,
            ),
            c"v@:@@".as_ptr(),
        );
        ffi::class_addMethod(
            class as *const AnyClass as *mut AnyClass,
            sel!(application:openFile:),
            std::mem::transmute::<
                extern "C" fn(&AnyObject, Sel, &AnyObject, &NSString) -> Bool,
                Imp,
            >(delegate_open_file),
            c"B@:@@".as_ptr(),
        );
    }
}

/// Register the `kAEOpenDocuments` handler. Called early (before
/// `run_native`, so the WillFinishLaunching observer is in place for cold
/// launch) and again from `App::new` (AppKit overwrites the registration
/// during launch; re-registering after launch covers warm opens).
pub fn install() {
    install_ae_handler();
    static OBSERVER: OnceLock<()> = OnceLock::new();
    OBSERVER.get_or_init(|| {
        // SAFETY: handler lives for the whole process and implements
        // `willFinishLaunching:`.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                handler(),
                sel!(willFinishLaunching:),
                Some(&NSString::from_str(
                    "NSApplicationWillFinishLaunchingNotification",
                )),
                None,
            );
        }
    });
}
