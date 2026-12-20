mod extra;
mod files;
mod native;
use anyhow::{Context, Result, bail, ensure};
use scovil_core::{Limit, packages::sha, s};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn main() {
    scovil_worker::serve(|id, input| {
        // The Manager enforces the actual task deadline and kills the process tree.
        let limit = Limit::new(86_400_000);
        if files::mutation(id) {
            files::change(id, input, &limit)
        } else {
            native::invoke(id, input, &limit)
        }
    })
}
