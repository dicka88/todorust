//! Prints a view as a list on paper, through the system's print panel.

use crate::config::Printer;

/// What goes on paper.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    pub title: String,
    pub groups: Vec<SheetGroup>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetGroup {
    /// Empty: no heading.
    pub title: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub depth: usize,
    pub done: bool,
    pub text: String,
    /// The date, the labels and so on, in gray after the name.
    pub note: String,
}

impl Printer {
    pub fn print(&self, sheet: Sheet) -> Result<(), String> {
        match self {
            Self::Memory(sheets) => {
                sheets.lock().expect("printed sheets").push(sheet);
                Ok(())
            }
            #[cfg(target_os = "macos")]
            Self::System => {
                // AppKit runs the panel on its own thread, not on the engine's.
                dispatch2::DispatchQueue::main().exec_async(move || {
                    mac::run(&sheet, None);
                });
                Ok(())
            }
            #[cfg(not(target_os = "macos"))]
            Self::System => Err("Printing is only there on macOS.".to_owned()),
        }
    }
}

/// Writes the pages to a PDF without asking anything. On the main thread only.
#[cfg(target_os = "macos")]
pub fn save_pdf(sheet: &Sheet, path: &std::path::Path) -> bool {
    mac::run(sheet, Some(path))
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::Path;

    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName,
        NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSPrintInfo, NSPrintJobSavingURL,
        NSPrintOperation, NSPrintSaveJob, NSPrintingPaginationMode, NSTextView,
    };
    use objc2_foundation::{
        NSAttributedString, NSCopying, NSDictionary, NSMutableAttributedString, NSPoint, NSRect,
        NSSize, NSString, NSURL,
    };

    use super::Sheet;

    const MARGIN: f64 = 54.0;

    fn styled(text: &str, font: &NSFont, color: &NSColor, indent: f64, after: f64) -> Retained<NSAttributedString> {
        let paragraph = NSMutableParagraphStyle::new();
        paragraph.setFirstLineHeadIndent(indent);
        // Lines that wrap start under the name, not under its box.
        paragraph.setHeadIndent(indent + 18.0);
        paragraph.setParagraphSpacing(after);
        // SAFETY: AppKit's constant strings.
        let keys = unsafe {
            [NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName]
        };
        let values: [&AnyObject; 3] = [font, color, &paragraph];
        let attributes = NSDictionary::from_slices(&keys, &values);
        // SAFETY: each attribute has the class AppKit documents for its key.
        unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &NSString::from_str(text),
                Some(&attributes),
            )
        }
    }

    fn text(sheet: &Sheet) -> Retained<NSMutableAttributedString> {
        let (black, gray) = (NSColor::blackColor(), NSColor::darkGrayColor());
        let (title, heading) = (NSFont::boldSystemFontOfSize(20.0), NSFont::boldSystemFontOfSize(12.0));
        let (body, note) = (NSFont::systemFontOfSize(11.0), NSFont::systemFontOfSize(9.0));
        let out = NSMutableAttributedString::new();
        out.appendAttributedString(&styled(&format!("{}\n", sheet.title), &title, &black, 0.0, 10.0));
        for group in &sheet.groups {
            if !group.title.is_empty() {
                let line = format!("\n{}\n", group.title);
                out.appendAttributedString(&styled(&line, &heading, &black, 0.0, 4.0));
            }
            for line in &group.lines {
                let indent = line.depth as f64 * 18.0;
                let mark = if line.done { "☑" } else { "☐" };
                let end = if line.note.is_empty() { "\n" } else { "" };
                let name = format!("{mark}  {}{end}", line.text);
                out.appendAttributedString(&styled(&name, &body, &black, indent, 5.0));
                if !line.note.is_empty() {
                    let line = format!("   {}\n", line.note);
                    out.appendAttributedString(&styled(&line, &note, &gray, indent, 5.0));
                }
            }
        }
        out
    }

    /// Prints with the system's panel, or into the file `save_to`. Whether it was printed, or the
    /// panel opened: that one is a sheet of the window, which goes on working behind it.
    pub fn run(sheet: &Sheet, save_to: Option<&Path>) -> bool {
        let Some(mtm) = MainThreadMarker::new() else { return false };
        let info = NSPrintInfo::sharedPrintInfo().copy();
        info.setLeftMargin(MARGIN);
        info.setRightMargin(MARGIN);
        info.setTopMargin(MARGIN);
        info.setBottomMargin(MARGIN);
        info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
        info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
        info.setHorizontallyCentered(false);
        info.setVerticallyCentered(false);
        if let Some(path) = save_to {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            // SAFETY: AppKit's constant strings, and a URL is what the key takes.
            unsafe {
                info.setJobDisposition(NSPrintSaveJob);
                info.dictionary().insert(NSPrintJobSavingURL, &*url as &AnyObject);
            }
        }

        let width = info.paperSize().width - 2.0 * MARGIN;
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, 100.0));
        let view = NSTextView::initWithFrame(NSTextView::alloc(mtm), frame);
        view.setDrawsBackground(false);
        view.setVerticallyResizable(true);
        // SAFETY: the view is new, and only this function has it.
        if let Some(storage) = unsafe { view.textStorage() } {
            storage.setAttributedString(&text(sheet));
        }
        view.sizeToFit();

        let operation = NSPrintOperation::printOperationWithView_printInfo(&view, &info);
        operation.setJobTitle(Some(&NSString::from_str(&sheet.title)));
        operation.setShowsPrintPanel(save_to.is_none());
        operation.setShowsProgressPanel(save_to.is_none());
        if save_to.is_some() {
            return operation.runOperation();
        }
        // Not `runOperation`: it would hold up the main queue, and the app, until the panel closes.
        let app = NSApplication::sharedApplication(mtm);
        let shown = || app.windows().iter().find(|w| w.isVisible() && w.canBecomeMainWindow());
        let Some(window) = app.keyWindow().or_else(|| app.mainWindow()).or_else(shown) else {
            return false;
        };
        // SAFETY: with no delegate there is no selector to call and no context to pass.
        unsafe {
            operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                &window,
                None,
                None,
                std::ptr::null_mut(),
            );
        }
        true
    }
}
