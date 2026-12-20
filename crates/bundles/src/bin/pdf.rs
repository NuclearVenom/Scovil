use anyhow::{Context, Result, bail, ensure};
use lopdf::{Document, Object, ObjectId, Stream, dictionary};
use scovil_worker::*;
#[path = "../docx.rs"]
mod docx;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path, process::Command};

fn main() {
    serve(run)
}
fn load(path: &str) -> Result<Document> {
    let d = Document::load(path)?;
    ensure!(!d.is_encrypted(), "encrypted PDF unsupported");
    ensure!(!d.get_pages().is_empty(), "no pages");
    Ok(d)
}
fn selection(expr: &str, count: u32) -> Result<Vec<u32>> {
    let mut list = vec![];
    let mut seen = BTreeSet::new();
    for chunk in expr.split(',') {
        let (l, r) = chunk.split_once('-').unwrap_or((chunk, chunk));
        let (l, r) = (l.trim().parse::<u32>()?, r.trim().parse::<u32>()?);
        ensure!(1 <= l && l <= r && r <= count, "invalid page range {chunk}");
        for n in l..=r {
            ensure!(seen.insert(n), "duplicate page {n}");
            list.push(n)
        }
    }
    Ok(list)
}
// Move inherited page attributes onto leaves before replacing the page tree.
fn attach(doc: &mut Document, ids: &[ObjectId]) -> Result<()> {
    ensure!(!ids.is_empty(), "cannot create an empty PDF");
    let parent = doc.new_object_id();
    for &id in ids {
        let mut page = doc.get_object(id)?.as_dict()?.clone();
        let mut ancestor = page.get(b"Parent").and_then(Object::as_reference).ok();
        let mut seen = BTreeSet::new();
        while let Some(a) = ancestor {
            ensure!(seen.insert(a), "cyclic page tree");
            let dict = doc.get_object(a)?.as_dict()?;
            for key in ["Resources", "MediaBox", "CropBox", "Rotate"] {
                if !page.has(key.as_bytes())
                    && let Ok(v) = dict.get(key.as_bytes())
                {
                    page.set(key, v.clone())
                }
            }
            ancestor = dict.get(b"Parent").and_then(Object::as_reference).ok();
        }
        page.set("Parent", parent);
        doc.objects.insert(id, page.into());
    }
    let kids = ids
        .iter()
        .copied()
        .map(Object::Reference)
        .collect::<Vec<_>>();
    doc.objects.insert(
        parent,
        dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>ids.len() as i64}.into(),
    );
    let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>parent});
    doc.trailer.set("Root", root);
    doc.prune_objects();
    Ok(())
}
fn combine(a: &Value, photos: bool) -> Result<Document> {
    let mut doc = Document::with_version("1.7");
    let mut ids = vec![];
    for path in a["inputs"].as_array().context("inputs")? {
        let path = path.as_str().context("path")?;
        if photos {
            let (w, h) = image::image_dimensions(path)?;
            ensure!(u64::from(w) * u64::from(h) <= 50_000_000, "image too large");
            let rgb = image::open(path)?.to_rgb8();
            let pic=doc.add_object(Stream::new(dictionary!{"Type"=>"XObject","Subtype"=>"Image","Width"=>w,"Height"=>h,"ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8},rgb.into_raw()));
            let content = doc.add_object(Stream::new(
                dictionary! {},
                format!("q {w} 0 0 {h} 0 0 cm /Photo Do Q").into_bytes(),
            ));
            ids.push(doc.add_object(dictionary!{"Type"=>"Page","MediaBox"=>vec![0.into(),0.into(),w.into(),h.into()],"Resources"=>dictionary!{"XObject"=>dictionary!{"Photo"=>pic}},"Contents"=>content}));
        } else {
            let mut src = load(path)?;
            src.renumber_objects_with(doc.max_id + 1);
            ids.extend(src.get_pages().into_values());
            doc.max_id = src.max_id;
            doc.objects.extend(src.objects);
        }
    }
    attach(&mut doc, &ids)?;
    doc.compress();
    Ok(doc)
}
fn run(op: &str, a: &Value) -> Result<Value> {
    let mut pdf = match op {
        "pdf.merge" | "pdf.from-images" => combine(a, op == "pdf.from-images")?,
        _ => load(field(a, "input")?)?,
    };
    let pages = pdf.get_pages();
    let count = pages.len() as u32;
    match op {
        "pdf.info" => return Ok(json!({"pages":count,"version":pdf.version})),
        "pdf.text-docx" => {
            docx::export(&pdf, field(a, "output")?)?;
            return Ok(json!({"pages":count,"textOnly":true}));
        }
        "pdf.text" => {
            return Ok(json!({"text":pdf.extract_text(&(1..=count).collect::<Vec<_>>())?}));
        }
        "pdf.merge" | "pdf.from-images" => {}
        "pdf.compress" => {
            pdf.prune_objects();
            pdf.compress();
        }
        "pdf.reorder" | "pdf.delete" | "pdf.extract" => {
            let mut order = if op == "pdf.extract" {
                let (first, last) = (number(a, "first")?, number(a, "last")?);
                ensure!(
                    first > 0 && first <= last && last <= count,
                    "invalid interval"
                );
                (first..=last).collect()
            } else {
                selection(field(a, "pages")?, count)?
            };
            if op == "pdf.reorder" {
                ensure!(order.len() == pages.len(), "list every page exactly once")
            }
            if op == "pdf.delete" {
                let removed: BTreeSet<_> = order.into_iter().collect();
                order = (1..=count).filter(|i| !removed.contains(i)).collect();
            }
            attach(
                &mut pdf,
                &order.iter().map(|n| pages[n]).collect::<Vec<_>>(),
            )?;
        }
        "pdf.split" | "pdf.render" => {
            let dir = Path::new(field(a, "directory")?);
            let mut files = vec![];
            if op == "pdf.render" {
                let dpi = a["dpi"].as_u64().unwrap_or(144);
                ensure!((36..=600).contains(&dpi), "dpi 36..600");
                let out = Command::new("pdftoppm")
                    .args(["-png", "-r", &dpi.to_string(), field(a, "input")?])
                    .arg(dir.join("page"))
                    .output()
                    .context("install Poppler pdftoppm")?;
                ensure!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
                for f in dir.read_dir()? {
                    files.push(f?.file_name().to_string_lossy().into_owned())
                }
                files.sort();
                ensure!(files.len() == pages.len(), "incomplete render");
            } else {
                for (n, id) in pages {
                    let mut one = pdf.clone();
                    attach(&mut one, &[id])?;
                    let name = format!("page-{n:04}.pdf");
                    one.save(dir.join(&name))?;
                    files.push(name);
                }
            }
            return Ok(json!({"files":files}));
        }
        "pdf.rotate" => {
            let deg = number(a, "degrees")?;
            ensure!([0, 90, 180, 270].contains(&deg), "invalid rotation");
            for id in pages.values() {
                pdf.get_object_mut(*id)?
                    .as_dict_mut()?
                    .set("Rotate", Object::Integer(deg.into()));
            }
        }
        _ => bail!("unknown operation"),
    }
    pdf.save(field(a, "output")?)?;
    Ok(json!({"pages":pdf.get_pages().len()}))
}
