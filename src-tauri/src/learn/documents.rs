//! Texte d'un document à étudier : texte brut, PDF, Word ou page web enregistrée.

use crate::{security::paths, tools::readable};
use std::{fs, io::Read, path::Path};

pub const EXTENSIONS: &[&str] = &["pdf", "docx", "md", "txt", "html", "htm", "csv", "json", "xml", "yaml", "yml", "log", "rst"];
const MAX_FILE: u64 = 30 * 1024 * 1024;
const MAX_TEXT: usize = 3_000_000;
/// Longueur visée d'un passage, en caractères.
const PART: usize = 1200;

/// Lit le texte d'un fichier. Un PDF scanné, sans texte, est refusé.
pub fn extract(path: &Path) -> Result<String, String> {
    if paths::is_secret_file(path) {
        return Err(tr!("Ce fichier contient probablement des secrets : MOCHI ne l'étudie pas.", "This file probably contains secrets: MOCHI does not study it.").into());
    }
    let size = fs::metadata(path).map_err(|e| trf!("Fichier illisible : {e}", "Unreadable file: {e}"))?.len();
    if size > MAX_FILE {
        return Err(tr!("Ce document dépasse 30 Mo.", "This document is larger than 30 MB.").into());
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let text = match ext.as_str() {
        "pdf" => pdf(path)?,
        "docx" => docx(path)?,
        _ => {
            let bytes = fs::read(path).map_err(|e| trf!("Fichier illisible : {e}", "Unreadable file: {e}"))?;
            if bytes.contains(&0) {
                return Err(tr!("Format non pris en charge. MOCHI étudie les PDF, les .docx et les fichiers texte.", "Unsupported format. MOCHI studies PDF, .docx and text files.").into());
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if matches!(ext.as_str(), "html" | "htm") { readable(&text) } else { text }
        }
    };
    let text = text.replace("\r\n", "\n");
    if text.trim().is_empty() {
        return Err(tr!("Aucun texte trouvé. Un document scanné ne contient que des images.", "No text found. A scanned document contains only images.").into());
    }
    if text.chars().count() > MAX_TEXT {
        return Err(tr!("Ce document est trop long : 3 millions de caractères au plus.", "This document is too long: 3 million characters at most.").into());
    }
    Ok(text)
}

fn pdf(path: &Path) -> Result<String, String> {
    // Le lecteur de PDF peut paniquer sur un fichier abîmé.
    let read = std::panic::catch_unwind(|| pdf_extract::extract_text(path));
    match read {
        Ok(Ok(text)) => Ok(text),
        Ok(Err(e)) => Err(trf!("PDF illisible : {e}", "Unreadable PDF: {e}")),
        Err(_) => Err(tr!("PDF illisible : le fichier est abîmé ou protégé.", "Unreadable PDF: the file is damaged or protected.").into()),
    }
}

/// Un .docx est une archive : le texte est dans word/document.xml.
fn docx(path: &Path) -> Result<String, String> {
    let bad = |e: String| trf!("Document Word illisible : {e}", "Unreadable Word document: {e}");
    let file = fs::File::open(path).map_err(|e| bad(e.to_string()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| bad(e.to_string()))?;
    let entry = archive.by_name("word/document.xml").map_err(|e| bad(e.to_string()))?;
    let mut xml = String::new();
    // Taille limitée : une petite archive peut cacher un fichier énorme.
    entry.take(MAX_FILE).read_to_string(&mut xml).map_err(|e| bad(e.to_string()))?;
    let mut out = String::new();
    // Seul le contenu des balises <w:t> est du texte.
    for piece in xml.split('<').skip(1) {
        let (tag, text) = piece.split_once('>').unwrap_or((piece, ""));
        match tag.split([' ', '/']).find(|t| !t.is_empty()).unwrap_or("") {
            "w:t" if !tag.starts_with('/') && !tag.ends_with('/') => out += &unescape(text),
            "w:p" if tag.starts_with('/') => out += "\n\n",
            "w:tab" | "w:br" => out.push(' '),
            _ => {}
        }
    }
    Ok(out)
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Découpe en passages, de préférence entre deux paragraphes.
pub fn split(text: &str) -> Vec<String> {
    let (mut out, mut part, mut len) = (vec![], String::new(), 0);
    let mut room = |part: &mut String, len: &mut usize, wanted: usize| {
        if *len + wanted > PART {
            if !part.trim().is_empty() {
                out.push(part.trim().to_string());
            }
            part.clear();
            *len = 0;
        }
    };
    for paragraph in text.replace("\r\n", "\n").split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        room(&mut part, &mut len, paragraph.chars().count());
        for word in paragraph.split_inclusive(char::is_whitespace) {
            // Un « mot » démesuré, par exemple des données encodées, est coupé net.
            for piece in word.chars().collect::<Vec<_>>().chunks(PART) {
                room(&mut part, &mut len, piece.len());
                part.extend(piece);
                len += piece.len();
            }
        }
        part += "\n\n";
        len += 2;
    }
    room(&mut part, &mut len, PART + 1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn decoupe_sans_rien_perdre() {
        let text = format!("Titre\n\n{}\n\n{}", "mot ".repeat(1000), "x".repeat(3000));
        let parts = split(&text);
        assert!(parts.iter().all(|p| p.chars().count() <= PART));
        let join = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(join(&parts.join(" ")), join(&text));
    }

    #[test]
    fn lit_un_document_word() {
        let path = std::env::temp_dir().join(format!("mochi-{}.docx", crate::memory::new_id()));
        let mut z = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"<w:document><w:p><w:pPr><w:tabs/></w:pPr><w:r><w:t xml:space=\"preserve\">Prix &lt; 10 </w:t></w:r><w:r><w:t>euros</w:t></w:r></w:p><w:p><w:r><w:t>Fin</w:t></w:r></w:p></w:document>").unwrap();
        z.finish().unwrap();
        let text = extract(&path);
        fs::remove_file(&path).unwrap();
        assert_eq!(text.unwrap().split_whitespace().collect::<Vec<_>>().join(" "), "Prix < 10 euros Fin");
    }

    #[test]
    fn refuse_ce_qui_ne_se_lit_pas() {
        let dir = std::env::temp_dir().join(format!("mochi-doc-{}", crate::memory::new_id()));
        fs::create_dir_all(&dir).unwrap();
        for (name, content) in [("a.bin", &b"\0\x01"[..]), (".env", b"CLE=1"), ("vide.txt", b" \n"), ("faux.pdf", b"pas un pdf"), ("faux.docx", b"non")] {
            fs::write(dir.join(name), content).unwrap();
            assert!(extract(&dir.join(name)).is_err(), "{name}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
