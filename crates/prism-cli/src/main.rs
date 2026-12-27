use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use clap::{Parser, Subcommand};
use indicatif::{ProgressBar, ProgressStyle};
use prism_core::{download_file, extract_zip_parallel, DownloadOptions};

#[derive(Parser)]
#[command(name = "prism", version, about = "Fast Rust download manager & extractor")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Download a file using parallel HTTP Range segments (with resume support)
    Download {
        /// URL to download
        url: String,

        /// Destination file path (defaults to filename from header/URL)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Number of parallel connections
        #[arg(short = 'j', long, default_value_t = 8)]
        connections: usize,

        /// Optional expected SHA-256 hex digest for integrity verification
        #[arg(long)]
        sha256: Option<String>,

        /// Automatically extract the downloaded file if it is a .zip archive
        #[arg(long)]
        extract: bool,

        /// Target folder for --extract (defaults to archive stem)
        #[arg(long)]
        extract_dir: Option<PathBuf>,
    },

    /// Extract a .zip archive using parallel worker threads
    Extract {
        /// Path to the .zip archive
        archive: PathBuf,

        /// Destination directory
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_target(false)
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Download {
            url,
            output,
            connections,
            sha256,
            extract,
            extract_dir,
        } => {
            let pb = Arc::new(ProgressBar::new_spinner());
            let started = Instant::now();
            let pb_cb = pb.clone();

            let init_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let init_cb = init_flag.clone();

            let progress = Arc::new(move |done: u64, total: Option<u64>| {
                if let Some(len) = total {
                    if !init_cb.swap(true, std::sync::atomic::Ordering::Relaxed) {
                        pb_cb.set_length(len);
                        pb_cb.set_style(
                            ProgressStyle::with_template(
                                "{spinner:.cyan} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {bytes}/{total_bytes} ({bytes_per_sec}, ETA {eta})",
                            )
                            .unwrap_or_else(|_| ProgressStyle::default_bar())
                            .progress_chars("=> "),
                        );
                    }
                    pb_cb.set_position(done);
                } else {
                    pb_cb.set_message(format!("{done} bytes"));
                }
            });

            let mut opts = DownloadOptions::new(url);
            opts.output_path = output;
            opts.connections = connections;
            opts.expected_sha256 = sha256;
            opts.progress = Some(progress);

            let res = download_file(opts).await?;
            let initialized_bar = init_flag.load(std::sync::atomic::Ordering::Relaxed);
            if initialized_bar {
                pb.finish_with_message("Done");
            } else {
                pb.finish_and_clear();
            }

            let elapsed = started.elapsed().as_secs_f64();
            let speed_mb = if elapsed > 0.0 {
                (res.bytes_written as f64 / (1024.0 * 1024.0)) / elapsed
            } else {
                0.0
            };

            println!(
                "Saved {} ({} bytes) in {:.2}s ({:.2} MB/s, {} segment(s))",
                res.output_path.display(),
                res.bytes_written,
                elapsed,
                speed_mb,
                res.used_segments
            );

            if let Some(hash) = res.sha256 {
                println!("SHA-256 verified: {hash}");
            }

            if extract {
                let dest = extract_dir.unwrap_or_else(|| {
                    let stem = res
                        .output_path
                        .file_stem()
                        .unwrap_or_default()
                        .to_os_string();
                    res.output_path.with_file_name(stem)
                });
                run_extract(&res.output_path, &dest)?;
            }
        }
        Commands::Extract { archive, output } => {
            let dest = output.unwrap_or_else(|| {
                let stem = archive.file_stem().unwrap_or_default().to_os_string();
                archive.with_file_name(stem)
            });
            run_extract(&archive, &dest)?;
        }
    }

    Ok(())
}

fn run_extract(archive: &std::path::Path, dest: &std::path::Path) -> Result<()> {
    let started = Instant::now();
    let report = extract_zip_parallel(archive, dest)?;
    println!(
        "Extracted {} file(s) ({} bytes) to {} in {:.2}s",
        report.files_extracted,
        report.bytes_extracted,
        dest.display(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}
