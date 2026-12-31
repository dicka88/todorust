//! Prints a long list through AppKit into a PDF, with no panel and no printer.

#[cfg(target_os = "macos")]
fn main() {
    use todorust::print::{Line, Sheet, SheetGroup, save_pdf};

    let lines = (1..=120)
        .map(|n| Line {
            depth: usize::from(n % 4 == 0),
            done: n % 7 == 0,
            text: format!("Task {n}: rapat tim, naïve café ✓ {}", "and a longer name ".repeat(n % 9)),
            note: if n % 2 == 0 { "Today 09:00 · P1 · @focus".to_owned() } else { String::new() },
        })
        .collect();
    let sheet = Sheet {
        title: "Studio".to_owned(),
        groups: vec![SheetGroup { title: "Doing".to_owned(), lines }],
    };
    let path = std::env::temp_dir().join(format!("todorust-print-{}.pdf", std::process::id()));
    assert!(save_pdf(&sheet, &path), "AppKit printed");
    let pdf = std::fs::read(&path).expect("the PDF was written");
    assert!(pdf.starts_with(b"%PDF-"));
    let page = b"/Type /Page ";
    let pages = pdf.windows(page.len()).filter(|w| w == page).count();
    assert!(pages > 1, "a long list takes several pages, not {pages}");
    if std::env::var_os("KEEP_PDF").is_some() {
        println!("{}", path.display());
    } else {
        std::fs::remove_file(&path).expect("the PDF is removed");
    }
    println!("test prints_a_long_list ... ok ({pages} pages)");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
