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
use objc2::{define_class, msg_send, rc::Retained, sel, AnyThread};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSObject};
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

/// Register the `kAEOpenDocuments` handler. Must be called after
/// NSApplication has launched (e.g. from `App::new`): AppKit installs its
/// own open-documents dispatch during launch and overwrites earlier
/// registrations, which surfaces as "cannot open files in the ... format".
pub fn install() {
    static HANDLER: OnceLock<Retained<OpenDocumentsHandler>> = OnceLock::new();
    let handler = HANDLER.get_or_init(|| unsafe { msg_send![OpenDocumentsHandler::alloc(), init] });
    // SAFETY: the handler object lives for the whole process (OnceLock) and
    // implements `handleOpenDocuments:withReplyEvent:` with the signature
    // NSAppleEventManager expects.
    unsafe {
        NSAppleEventManager::sharedAppleEventManager()
            .setEventHandler_andSelector_forEventClass_andEventID(
                handler,
                sel!(handleOpenDocuments:withReplyEvent:),
                K_CORE_EVENT_CLASS,
                K_AE_OPEN_DOCUMENTS,
            );
    }
}
