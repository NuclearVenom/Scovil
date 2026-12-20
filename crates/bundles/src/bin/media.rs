use anyhow::{Result, bail, ensure};
use scovil_worker::*;
use serde_json::{Value, json};
use std::process::Command;
fn main() {
    serve(run)
}
fn run(op: &str, a: &Value) -> Result<Value> {
    let input = field(a, "input")?;
    let probe = op == "media.probe";
    let mut cmd = Command::new(if probe { "ffprobe" } else { "ffmpeg" });
    cmd.args([
        "-v",
        "error",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        "mov,matroska,webm,avi,wav,flac,mp3,ogg,mpeg,mpegts,aac",
    ]);
    if probe {
        cmd.args(["-show_streams", "-show_format", "-of", "json", input]);
    } else {
        cmd.args(["-nostdin", "-y", "-i", input]);
        let out = field(a, "output")?;
        match op {
            "media.mp3" => {
                ensure!(out.ends_with(".mp3"), "expected .mp3");
                cmd.args(["-map", "0:a:0", "-c:a", "libmp3lame", "-q:a", "2"]);
            }
            "media.compress" | "media.trim" => {
                if op == "media.trim" {
                    let start = a["start"].as_f64().unwrap_or(-1.);
                    let duration = a["duration"].as_f64().unwrap_or(0.);
                    ensure!(
                        start >= 0. && duration > 0.,
                        "expected positive duration and nonnegative start"
                    );
                    cmd.args(["-ss", &start.to_string(), "-t", &duration.to_string()]);
                }
                if out.ends_with(".mp4") {
                    let crf = match a["quality"].as_str().unwrap_or("medium") {
                        "high" => "20",
                        "medium" => "26",
                        "low" => "32",
                        _ => bail!("use high, medium or low"),
                    };
                    cmd.args([
                        "-map",
                        "0:v:0",
                        "-map",
                        "0:a:0?",
                        "-c:v",
                        "libx264",
                        "-crf",
                        crf,
                        "-vf",
                        "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                        "-pix_fmt",
                        "yuv420p",
                        "-c:a",
                        "aac",
                        "-movflags",
                        "+faststart",
                    ]);
                } else {
                    ensure!(
                        op == "media.trim" && (out.ends_with(".mp3") || out.ends_with(".wav")),
                        "expected .mp4, or .mp3/.wav for audio trim"
                    );
                    cmd.args([
                        "-map",
                        "0:a:0",
                        "-c:a",
                        if out.ends_with(".mp3") {
                            "libmp3lame"
                        } else {
                            "pcm_s16le"
                        },
                    ]);
                }
            }
            "media.wav" => {
                ensure!(out.ends_with(".wav"), "expected .wav");
                cmd.args(["-map", "0:a:0", "-c:a", "pcm_s16le", "-f", "wav"]);
            }
            "media.frame" => {
                ensure!(out.ends_with(".png"), "expected .png");
                cmd.args(["-frames:v", "1", "-c:v", "png", "-f", "image2"]);
            }
            _ => bail!("unknown operation"),
        }
        cmd.arg(out);
    }
    let result = cmd.output()?;
    ensure!(
        result.status.success(),
        "engine failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    if probe {
        Ok(serde_json::from_slice(&result.stdout)?)
    } else {
        Ok(json!({}))
    }
}
