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
    define_class, ffi, msg_send,
    rc::Retained,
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
    let mut queue = PENDING.lock().unwrap_or_else(|e| {
        eprintln!("nufolio: macOS open queue mutex was poisoned; recovering");
        e.into_inner()
    });
    std::mem::take(&mut *queue)
}

/// Remember the egui context so the Apple Event handler can wake the UI.
pub fn set_repaint_ctx(ctx: egui::Context) {
    let _ = REPAINT_CTX.set(ctx);
}

fn is_epub_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
}

fn queue_path(path: PathBuf) {
    if !is_epub_path(&path) {
        eprintln!(
            "nufolio: ignoring non-EPUB file from macOS open event: {}",
            path.display()
        );
        return;
    }
    {
        let mut queue = PENDING.lock().unwrap_or_else(|e| {
            eprintln!("nufolio: macOS open queue mutex was poisoned; recovering");
            e.into_inner()
        });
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
    filenames: *const AnyObject,
) {
    if filenames.is_null() {
        return;
    }
    let (Some(ns_array_cls), Some(ns_string_cls)) =
        (AnyClass::get(c"NSArray"), AnyClass::get(c"NSString"))
    else {
        return;
    };
    // SAFETY: checked non-null and verified class membership via isKindOfClass:
    // before reading count/elements or dereferencing as NSString.
    unsafe {
        let is_array: Bool = msg_send![filenames, isKindOfClass: ns_array_cls];
        if !is_array.as_bool() {
            eprintln!("nufolio: application:openFiles: received non-NSArray payload");
            return;
        }
        let count: usize = msg_send![filenames, count];
        for index in 0..count {
            let item: *const AnyObject = msg_send![filenames, objectAtIndex: index];
            if item.is_null() {
                continue;
            }
            let is_string: Bool = msg_send![item, isKindOfClass: ns_string_cls];
            if !is_string.as_bool() {
                continue;
            }
            let ns_str: &NSString = &*(item as *const NSString);
            queue_path(PathBuf::from(ns_str.to_string()));
        }
    }
}

/// `application:openFile:` injected into winit's delegate class.
extern "C" fn delegate_open_file(
    _this: &AnyObject,
    _sel: Sel,
    _app: &AnyObject,
    filename: *const AnyObject,
) -> Bool {
    if filename.is_null() {
        return Bool::NO;
    }
    let Some(ns_string_cls) = AnyClass::get(c"NSString") else {
        return Bool::NO;
    };
    // SAFETY: checked non-null and verified NSString class membership.
    unsafe {
        let is_string: Bool = msg_send![filename, isKindOfClass: ns_string_cls];
        if !is_string.as_bool() {
            return Bool::NO;
        }
        let ns_str: &NSString = &*(filename as *const NSString);
        let path = PathBuf::from(ns_str.to_string());
        if !is_epub_path(&path) {
            return Bool::NO;
        }
        queue_path(path);
    }
    Bool::YES
}

fn inject_delegate_open_methods() {
    let Some(class) = AnyClass::get(c"WinitApplicationDelegate") else {
        eprintln!("nufolio: WinitApplicationDelegate class not found; Finder open hooks skipped");
        return;
    };
    // SAFETY: signatures match NSApplicationDelegate's optional
    // application:openFiles: (v@:@@) and application:openFile: (B@:@@);
    // class_addMethod returns false if the method already exists.
    unsafe {
        let added_files = ffi::class_addMethod(
            class as *const AnyClass as *mut AnyClass,
            sel!(application:openFiles:),
            std::mem::transmute::<extern "C" fn(&AnyObject, Sel, &AnyObject, *const AnyObject), Imp>(
                delegate_open_files,
            ),
            c"v@:@@".as_ptr(),
        );
        if !added_files.as_bool() {
            eprintln!("nufolio: application:openFiles: already present on delegate");
        }
        let added_file = ffi::class_addMethod(
            class as *const AnyClass as *mut AnyClass,
            sel!(application:openFile:),
            std::mem::transmute::<
                extern "C" fn(&AnyObject, Sel, &AnyObject, *const AnyObject) -> Bool,
                Imp,
            >(delegate_open_file),
            c"B@:@@".as_ptr(),
        );
        if !added_file.as_bool() {
            eprintln!("nufolio: application:openFile: already present on delegate");
        }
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
