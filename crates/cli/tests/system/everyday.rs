use super::*;
#[test]
#[ignore = "requires image and PDF packages"]
fn export_and_graphics() {
    use lopdf::{Document, Stream, dictionary};
    use std::io::Read;
    let d = setup(&["pdf", "images"]);
    let root = d.path();
    let mut pdf = Document::with_version("1.5");
    let parent = pdf.new_object_id();
    let font=pdf.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica","Encoding"=>"WinAnsiEncoding"});
    let content = pdf.add_object(Stream::new(
        dictionary! {},
        b"BT /F1 14 Tf 10 50 Td (Tea & coffee) Tj ET".to_vec(),
    ));
    let page = pdf.add_object(dictionary! {"Type"=>"Page","Parent"=>parent,"Contents"=>content});
    pdf.objects.insert(parent,dictionary!{"Type"=>"Pages","Kids"=>vec![page.into()],"Count"=>1,"MediaBox"=>vec![0.into(),0.into(),200.into(),100.into()],"Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}}}.into());
    let catalog = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>parent});
    pdf.trailer.set("Root", catalog);
    pdf.save(root.join("menu.pdf")).unwrap();
    cli(
        &d,
        &["pdf", "merge", "menu.pdf", "menu.pdf", "-o", "book.pdf"],
    );
    cli(&d, &["pdf", "text-docx", "book.pdf", "-o", "out.docx"]);
    let mut zip = zip::ZipArchive::new(fs::File::open(root.join("out.docx")).unwrap()).unwrap();
    assert!(zip.by_name("[Content_Types].xml").is_ok());
    assert!(zip.by_name("_rels/.rels").is_ok());
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert_eq!(xml.matches("Tea &amp; coffee").count(), 2);
    assert!(xml.contains("w:br"));
    let mut img = image::RgbImage::from_pixel(50, 40, image::Rgb([255; 3]));
    img.put_pixel(12, 20, image::Rgb([0; 3]));
    img.save(root.join("solid.png")).unwrap();
    image::RgbImage::from_pixel(10, 10, image::Rgb([250, 0, 0]))
        .save(root.join("mark.png"))
        .unwrap();
    cli(
        &d,
        &[
            "image",
            "watermark",
            "solid.png",
            "--overlay",
            "mark.png",
            "-o",
            "marked.png",
        ],
    );
    cli(
        &d,
        &[
            "image",
            "remove-background",
            "marked.png",
            "--tolerance",
            "10",
            "-o",
            "clear.png",
        ],
    );
    let rgba = image::open(root.join("clear.png")).unwrap().to_rgba8();
    assert_eq!(rgba.get_pixel(0, 0)[3], 0);
    assert_eq!(rgba.get_pixel(12, 20)[3], 255);
    assert_eq!(rgba.get_pixel(49, 39).0, [250, 0, 0, 255]);
}

fn setup(names: &[&str]) -> TempDir {
    let d = tempfile::tempdir().unwrap();
    real_registry(&d);
    let mut args = vec!["package", "install"];
    args.extend(names);
    cli(&d, &args);
    d
}
#[test]
#[ignore = "requires release images worker"]
fn target_jpeg() {
    let d = setup(&["images"]);
    let p = d.path();
    let mut state = 42u32;
    let img = image::RgbImage::from_fn(900, 600, |_, _| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        image::Rgb([(state >> 24) as u8, (state >> 16) as u8, (state >> 8) as u8])
    });
    img.save(p.join("noise.png")).unwrap();
    img.save(p.join("B.png")).unwrap();
    let v = cli(&d, &["image", "compress", "noise.png", "--size", "100kb"]);
    let bytes = fs::read(p.join("noise-compress.jpg")).unwrap();
    assert!(bytes.len() <= 100000 && bytes.starts_with(&[255, 216]));
    assert_eq!(v["bytes"], bytes.len());
    let decoded = image::load_from_memory(&bytes).unwrap();
    assert_eq!(decoded.width(), v["width"].as_u64().unwrap() as u32);
    assert!(decoded.width() > 100 && decoded.width() < 900);
    let quality = cli(
        &d,
        &[
            "image",
            "compress",
            "noise.png",
            "--quality",
            "72",
            "-o",
            "photo.jpg",
        ],
    );
    assert_eq!(quality["quality"], 72);
    assert_eq!(quality["width"], 900);
    let below = cli(
        &d,
        &[
            "image",
            "compress",
            "photo.jpg",
            "--size",
            "5mb",
            "-o",
            "already.jpg",
        ],
    );
    assert_eq!(below["unchanged"], true);
    assert_eq!(
        fs::read(p.join("photo.jpg")).unwrap(),
        fs::read(p.join("already.jpg")).unwrap()
    );
    let fit = cli(&d, &["image", "compress", "photo.jpg", "--size", "100kb"]);
    assert!(fit["bytes"].as_u64().unwrap() <= 100000);
    fail(
        &d,
        &[
            "image",
            "compress",
            "noise.png",
            "--size",
            "100",
            "-o",
            "tiny.jpg",
        ],
    );
    assert!(!p.join("tiny.jpg").exists());
    cli(
        &d,
        &[
            "image",
            "batch",
            "noise.png",
            "B.png",
            "--width",
            "400",
            "--size",
            "25KiB",
            "-o",
            "batch",
        ],
    );
    for f in ["noise.jpg", "B.jpg"] {
        let file = p.join("batch").join(f);
        assert!(file.metadata().unwrap().len() <= 25600);
        assert!(image::open(file).unwrap().width() <= 400);
    }
    cli(&d, &["image", "resize", "photo.jpg", "--width", "800"]);
    assert_eq!(
        image::open(p.join("photo-resize.jpg")).unwrap().width(),
        800
    );
}
#[test]
#[ignore = "requires PDF worker and Poppler"]
fn pdf_day() {
    let d = setup(&["pdf"]);
    let p = d.path();
    for (name, w, c) in [
        ("first.png", 120, [250, 0, 0]),
        ("second.png", 80, [0, 0, 250]),
    ] {
        image::RgbImage::from_pixel(w, 60, image::Rgb(c))
            .save(p.join(name))
            .unwrap();
    }
    cli(
        &d,
        &[
            "pdf",
            "from-images",
            "first.png",
            "second.png",
            "-o",
            "two.pdf",
        ],
    );
    cli(&d, &["pdf", "split", "two.pdf", "-o", "parts"]);
    cli(
        &d,
        &[
            "pdf",
            "merge",
            "parts/page-0002.pdf",
            "parts/page-0001.pdf",
            "two.pdf",
            "-o",
            "all.pdf",
        ],
    );
    let widths = |name: &str| {
        let pdf = lopdf::Document::load(p.join(name)).unwrap();
        pdf.get_pages()
            .into_values()
            .map(|id| {
                pdf.get_object(id)
                    .unwrap()
                    .as_dict()
                    .unwrap()
                    .get(b"MediaBox")
                    .unwrap()
                    .as_array()
                    .unwrap()[2]
                    .as_i64()
                    .unwrap()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(widths("all.pdf"), [80, 120, 120, 80]);
    cli(
        &d,
        &[
            "pdf",
            "reorder",
            "all.pdf",
            "--pages",
            "2,1,4,3",
            "-o",
            "sorted.pdf",
        ],
    );
    assert_eq!(widths("sorted.pdf"), [120, 80, 80, 120]);
    cli(
        &d,
        &[
            "pdf",
            "delete",
            "sorted.pdf",
            "--pages",
            "2-3",
            "-o",
            "short.pdf",
        ],
    );
    assert_eq!(widths("short.pdf"), [120, 120]);
    fail(
        &d,
        &[
            "pdf",
            "delete",
            "sorted.pdf",
            "--pages",
            "1-4",
            "-o",
            "empty.pdf",
        ],
    );
    fail(
        &d,
        &[
            "pdf",
            "reorder",
            "two.pdf",
            "--pages",
            "1,1",
            "-o",
            "duplicate.pdf",
        ],
    );
    cli(
        &d,
        &["pdf", "render", "all.pdf", "--dpi", "72", "-o", "render"],
    );
    let mut images = fs::read_dir(p.join("render"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect::<Vec<_>>();
    images.sort();
    assert_eq!(images.len(), 4);
    for (i, path) in images.iter().enumerate() {
        let img = image::open(path).unwrap().into_rgb8();
        assert!(img.get_pixel(20, 20)[if i == 0 || i == 3 { 2 } else { 0 }] > 220)
    }
    let mut doc = lopdf::Document::load(p.join("two.pdf")).unwrap();
    doc.add_object(lopdf::Object::string_literal("unused".repeat(10000)));
    doc.save(p.join("bloated.pdf")).unwrap();
    cli(
        &d,
        &["pdf", "compress", "bloated.pdf", "-o", "optimized.pdf"],
    );
    assert_eq!(widths("optimized.pdf"), [120, 80]);
    assert!(
        p.join("optimized.pdf").metadata().unwrap().len()
            < p.join("bloated.pdf").metadata().unwrap().len()
    );
}
#[test]
#[ignore = "requires ZIP worker"]
fn folders() {
    let d = setup(&["archives"]);
    let p = d.path();
    fs::create_dir_all(p.join("tree/one/two")).unwrap();
    fs::create_dir_all(p.join("tree/empty")).unwrap();
    fs::write(p.join("tree/one/two/été.txt"), "ok").unwrap();
    cli(&d, &["archive", "create", "tree", "-o", "files.zip"]);
    cli(&d, &["archive", "extract", "files.zip"]);
    assert_eq!(
        fs::read_to_string(p.join("files-extract/tree/one/two/été.txt")).unwrap(),
        "ok"
    );
    assert!(p.join("files-extract/tree/empty").is_dir());
    fail(&d, &["archive", "extract", "files.zip"]);
    fail(&d, &["archive", "create", "tree", "-o", "tree/bad.zip"]);
    let mut zip = zip::ZipWriter::new(fs::File::create(p.join("unsafe.zip")).unwrap());
    for name in ["safe.txt", "../escape.txt"] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"bad").unwrap();
    }
    zip.finish().unwrap();
    fail(&d, &["archive", "extract", "unsafe.zip", "-o", "partial"]);
    assert!(!p.join("partial").exists() && !p.join("escape.txt").exists());
}
#[test]
fn files() {
    let d = tempfile::tempdir().unwrap();
    basics(&d);
    let p = d.path();
    fs::write(p.join("original"), "keep").unwrap();
    cli(&d, &["files", "rename", "original", "new"]);
    assert_eq!(fs::read_to_string(p.join("new")).unwrap(), "keep");
    fs::write(p.join("other"), "other").unwrap();
    let status = cmd(&d)
        .args(["files", "rename", "new", "other"])
        .output()
        .unwrap();
    assert_eq!(status.status.code(), Some(2));
    assert_eq!(fs::read_to_string(p.join("other")).unwrap(), "other");
    fs::create_dir(p.join("out")).unwrap();
    for f in ["a.txt", "b.txt"] {
        fs::write(p.join(f), f).unwrap()
    }
    cli(
        &d,
        &[
            "files",
            "rename",
            "a.txt",
            "b.txt",
            "--prefix",
            "scan-",
            "--dry-run",
        ],
    );
    assert!(p.join("a.txt").exists());
    cli(
        &d,
        &["files", "rename", "a.txt", "b.txt", "--prefix", "scan-"],
    );
    assert!(p.join("scan-002.txt").exists());
    cli(&d, &["files", "move", "scan-001.txt", "--to", "out"]);
    cli(&d, &["files", "organize", "scan-002.txt", "--to", "out"]);
    let moved = "out/txt/scan-002.txt";
    assert_eq!(fs::read_to_string(p.join(moved)).unwrap(), "b.txt");
    fail(&d, &["files", "delete", moved]);
    assert!(p.join(moved).exists());
    cli(&d, &["files", "delete", moved, "--confirm"]);
    assert!(!p.join(moved).exists());
}
#[test]
#[ignore = "requires media worker and FFmpeg"]
fn transcodes() {
    let d = setup(&["media"]);
    assert!(
        Command::new("ffmpeg")
            .current_dir(d.path())
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x240:rate=20",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440",
                "-t",
                "3",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
                "movie.mp4"
            ])
            .status()
            .unwrap()
            .success()
    );
    cli(
        &d,
        &["video", "compress", "movie.mp4", "--quality", "medium"],
    );
    cli(
        &d,
        &[
            "video",
            "trim",
            "movie.mp4",
            "--start",
            "0.5",
            "--duration",
            "1",
            "-o",
            "cut.mp4",
        ],
    );
    cli(&d, &["video", "mp3", "movie.mp4", "-o", "music.mp3"]);
    cli(
        &d,
        &[
            "audio",
            "trim",
            "music.mp3",
            "--start",
            "1",
            "--duration",
            "1",
            "-o",
            "sample.wav",
        ],
    );
    let probe = |name: &str| cli(&d, &["media", "probe", name]);
    assert_eq!(
        probe("movie-compress.mp4")["streams"][0]["codec_name"],
        "h264"
    );
    assert_eq!(probe("music.mp3")["streams"][0]["codec_name"], "mp3");
    for file in ["cut.mp4", "sample.wav"] {
        let seconds = probe(file)["format"]["duration"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap();
        assert!((seconds - 1.).abs() < 0.15)
    }
}
