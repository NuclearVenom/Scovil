use anyhow::{Result, ensure};
use lopdf::Document;
use std::{fs::File, io::Write};
use zip::{ZipWriter, write::SimpleFileOptions};

// A minimal WordprocessingML package. The only source content is escaped text.
pub fn export(pdf: &Document, out: &str) -> Result<()> {
    ensure!(out.to_lowercase().ends_with(".docx"), "expected .docx");
    let mut zip = ZipWriter::new(File::create(out)?);
    let opts = SimpleFileOptions::default();
    zip.start_file("[Content_Types].xml", opts)?;
    zip.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#)?;
    zip.start_file("_rels/.rels", opts)?;
    zip.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#)?;
    zip.start_file("word/document.xml", opts)?;
    write!(
        zip,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#
    )?;
    let mut found = false;
    for page in pdf.get_pages().keys() {
        let text = pdf.extract_text(&[*page])?;
        found |= !text.trim().is_empty();
        if *page > 1 {
            write!(zip, r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#)?;
        }
        for line in text.lines() {
            let line = line
                .chars()
                .filter(|c| (*c >= ' ' || *c == '\t') && !matches!(c, '\u{fffe}' | '\u{ffff}'))
                .collect::<String>()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            write!(
                zip,
                r#"<w:p><w:r><w:t xml:space="preserve">{line}</w:t></w:r></w:p>"#
            )?;
        }
    }
    ensure!(
        found,
        "no embedded text found, scanned documents require OCR"
    );
    write!(zip, "</w:body></w:document>")?;
    zip.finish()?;
    Ok(())
}
