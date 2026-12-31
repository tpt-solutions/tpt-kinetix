//! `tpt-kinetix` — command-line interface for the TPT Kinetix media engine.

mod doctor;
mod package;
mod png;
mod splat;
mod thumbnails;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use tpt_kinetix_demux::Demuxer as _;
use tpt_kinetix_vision::{VisionDecoder, VisionDecoderImpl};

#[derive(Parser)]
#[command(
    name = "tpt-kinetix",
    version,
    about = "TPT Kinetix — memory-safe, hyper-concurrent media processing engine",
    long_about = None
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum SplatCommand {
    /// Convert a splat file. The output format follows its extension: .splt, .spz, .ply or .glb.
    /// GLB is glTF with the KHR_gaussian_splatting extension (static clouds).
    /// Sequences (SPLS or MP4 with an spls track) convert to .mp4 or .spls.
    #[command(after_help = "Examples:
  tpt-kinetix splat convert in.ply out.splt --lossy --position-bits 16 --attribute-bits 8
  tpt-kinetix splat convert in.spz out.ply")]
    Convert {
        /// Input PLY, SPZ or SPLT file.
        input: PathBuf,
        /// Output file; the extension picks the format.
        output: PathBuf,
        /// Quantise values (SPLT output only). Without this, SPLT is lossless.
        #[arg(long)]
        lossy: bool,
        /// Bits per position coordinate for --lossy (1-24).
        #[arg(long, default_value_t = 16, requires = "lossy")]
        position_bits: u8,
        /// Bits per other channel for --lossy (1-24). 8 matches SPZ's size.
        #[arg(long, default_value_t = 8, requires = "lossy")]
        attribute_bits: u8,
    },
    /// Print a summary of a splat file (format, splat count, SH degree, frame).
    Probe {
        /// Input splat file.
        input: PathBuf,
    },
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
enum Commands {
    /// Convert and inspect Gaussian splat files (PLY, SPZ, SPLT, SPLS).
    #[command(subcommand)]
    Splat(SplatCommand),
    /// Inspect a media container and print its tracks (demux-only, runnable today).
    #[command(after_help = "Examples:
  tpt-kinetix probe in.mp4
  tpt-kinetix probe --json in.webm
  tpt-kinetix probe https://example.com/in.mp4")]
    Probe {
        /// Input file path (MP4/ISO-BMFF, MPEG-TS, or Matroska/WebM), or an
        /// `http(s)://` URL for MP4 (probed with range requests).
        input: PathBuf,
        /// Emit ffprobe-shaped JSON instead of the human-readable summary, so
        /// other tools can consume `tpt-kinetix probe`.
        #[arg(long)]
        json: bool,
    },
    /// Copy an MP4's streams into a new MP4 without decoding (like `ffmpeg -c copy`).
    ///
    /// Video and audio are passed through bit-for-bit, including audio codecs
    /// Kinetix cannot decode. The input may be a file or an `http(s)://` URL.
    #[command(after_help = "Examples:
  tpt-kinetix remux in.webm out.mp4                  # WebM to MP4
  tpt-kinetix remux in.mp4 out.mp4 --faststart       # moov first, for progressive playback
  tpt-kinetix remux in.mp4 - --fragmented            # fragmented MP4 to stdout
  tpt-kinetix remux in.mp4 out.webm                  # MP4 to WebM
  tpt-kinetix remux in.webm out.ivf                  # first AV1/VP9 video track as IVF")]
    Remux {
        /// Input MP4 or WebM (path or http(s) URL).
        input: String,
        /// Output path. `.webm`/`.mkv` writes WebM, `.ivf` writes one AV1 or VP9 track
        /// as IVF, and anything else writes MP4.
        output: PathBuf,
        /// Move the index (`moov`) to the front so the file plays while downloading.
        #[arg(long)]
        faststart: bool,
        /// Write fragmented MP4 (init segment + `moof`/`mdat` fragments, as used
        /// by HLS-fMP4 and DASH). The output needs no seeking: use `-` for stdout.
        #[arg(long, conflicts_with = "faststart")]
        fragmented: bool,
        /// Target fragment length in milliseconds (cut at the next video key frame).
        #[arg(long, default_value_t = 2000, requires = "fragmented")]
        fragment_ms: u32,
    },
    /// Re-mux an untrusted file, keeping only royalty-free streams (AV1, VP9, Opus),
    /// and refuse it if it exceeds size limits. No decoding happens.
    #[command(after_help = "Examples:
  tpt-kinetix sanitize upload.webm clean.webm
  tpt-kinetix sanitize upload.mp4 clean.mp4 --max-total-mb 500")]
    Sanitize {
        /// Input file or http(s) URL: WebM or MP4.
        input: String,
        /// Output path; the extension picks the container, as for `remux`.
        output: PathBuf,
        /// Largest packet allowed, in bytes.
        #[arg(long, default_value_t = 16 * 1024 * 1024)]
        max_packet_bytes: usize,
        /// Most packets allowed.
        #[arg(long, default_value_t = 10_000_000)]
        max_packets: u64,
        /// Most media bytes allowed, in MiB.
        #[arg(long, default_value_t = 4096)]
        max_total_mb: u64,
    },
    /// Say whether a file will play in a browser, and why not (no decoding).
    #[command(after_help = "Examples:
  tpt-kinetix doctor in.webm
  tpt-kinetix doctor in.ivf      # exits non-zero: IVF has no browser path")]
    #[command(after_help = "Examples:
  tpt-kinetix doctor in.webm
  tpt-kinetix doctor --json in.mp4 | jq .playable")]
    Doctor {
        /// File to check: WebM, MP4, IVF or MPEG-TS.
        input: PathBuf,
        /// Emit the report as one JSON object (container, tracks, findings,
        /// `playable`) instead of text lines. The exit status is unchanged.
        #[arg(long)]
        json: bool,
    },
    /// Write stills from the keyframes of an AV1 or VP9 video, as PNG files.
    ///
    /// Only keyframes are decoded, so the cost is one read of the file and a
    /// decode per still. Video must be 8-bit 4:2:0.
    #[command(after_help = "Examples:
  tpt-kinetix thumbnails in.webm thumbs/            # 10 stills, evenly spread
  tpt-kinetix thumbnails in.mp4 thumbs/ --count 3")]
    Thumbnails {
        /// Input file: WebM, IVF or MP4 with an AV1 or VP9 video track.
        input: PathBuf,
        /// Output directory (created if missing).
        output: PathBuf,
        /// Number of stills, spread evenly over the keyframes.
        #[arg(long, default_value_t = 10)]
        count: usize,
        /// Also write `sprite.png`, a contact sheet of the stills with this many per row.
        #[arg(long)]
        sprite_columns: Option<usize>,
        /// Width of each tile in the contact sheet, in pixels.
        #[arg(long, default_value_t = 160, requires = "sprite_columns")]
        sprite_width: u32,
    },
    /// Package an MP4 into HLS (fMP4) and DASH: playlists, init and media segments.
    ///
    /// Reads only the MP4 index plus each segment's samples, so the input may
    /// be a file or an `http(s)://` URL of any size. Tracks become separate
    /// renditions (`master.m3u8`, `track-N.m3u8`, `init-N.mp4`, `seg-N-M.m4s`,
    /// `manifest.mpd`).
    #[command(after_help = "Examples:
  tpt-kinetix package in.mp4 out/                    # HLS + DASH, 6 s segments
  tpt-kinetix package in.mp4 out/ --segment-seconds 4")]
    Package {
        /// Input MP4 (path or http(s) URL).
        input: String,
        /// Output directory.
        output: PathBuf,
        /// Target segment length in seconds (cut at the next video key frame).
        #[arg(long, default_value_t = 6.0)]
        segment_seconds: f64,
        /// Protect the output with CENC (ClearKey): the key ID, 32 hex digits.
        /// Needs `--cenc-key`. Applies to the fMP4 segments, not to the manifests.
        #[arg(long, requires = "cenc_key")]
        cenc_key_id: Option<String>,
        /// The content key for `--cenc-key-id`, 32 hex digits (AES-128).
        #[arg(long, requires = "cenc_key_id")]
        cenc_key: Option<String>,
        /// CENC scheme: `cenc` (AES-CTR), `cbcs` (AES-CBC, every block) or
        /// `cbcs-pattern` (AES-CBC, 1 block in 10, as HLS and most players expect).
        #[arg(long, default_value = "cenc")]
        cenc_scheme: String,
    },
    /// Run a live server: publish AV1/VP9 + Opus WebM over HTTP, play it as live HLS.
    ///
    /// Publishers `POST` a WebM to `/ingest/<key>` (for example `ffmpeg -re -i in
    /// -c copy -f webm -method POST http://host:8080/ingest/cam`); viewers open
    /// `/<key>/master.m3u8`. Royalty-free codecs only: AV1 or VP9 video, Opus audio.
    Live {
        /// Port to listen on.
        #[arg(long, default_value_t = 8080)]
        port: u16,
        /// Target segment length in seconds (cut at the next video key frame).
        #[arg(long, default_value_t = 2.0)]
        segment_seconds: f64,
        /// Segments listed in a playlist.
        #[arg(long, default_value_t = 6)]
        window: usize,
        /// Target partial-segment length in seconds for low-latency HLS
        /// (`EXT-X-PART` + blocking playlist reload); 0 disables parts.
        #[arg(long, default_value_t = 0.333)]
        part_seconds: f64,
        /// CENC key ID (32 hex digits) to protect the fMP4 segments with ClearKey.
        /// Needs `--cenc-key`. The playlists carry the key line and `/<key>/key.json`
        /// serves the license.
        #[arg(long, requires = "cenc_key")]
        cenc_key_id: Option<String>,
        /// The content key for `--cenc-key-id`, 32 hex digits (AES-128).
        #[arg(long, requires = "cenc_key_id")]
        cenc_key: Option<String>,
        /// CENC scheme: `cenc` (AES-CTR), `cbcs` (AES-CBC, every block) or
        /// `cbcs-pattern` (AES-CBC, 1 block in 10, as HLS and most players expect).
        #[arg(long, default_value = "cenc")]
        cenc_scheme: String,
        /// Listen on all interfaces instead of localhost only.
        #[arg(long)]
        public: bool,
        /// Also accept Enhanced RTMP publishers (AV1/VP9 + Opus) on this port, e.g. 1935;
        /// they publish to `rtmp://host:port/live/<key>` and play at `/<key>/master.m3u8`.
        #[arg(long)]
        rtmp_port: Option<u16>,
        /// Require this token from HTTP publishers (`Authorization: Bearer <t>` or `?token=<t>`).
        #[arg(long)]
        publish_token: Option<String>,
        /// Drop an HTTP publisher that sends nothing for this many seconds.
        #[arg(long)]
        idle_timeout: Option<f64>,
        /// Refuse a publish when this many streams are already live.
        #[arg(long)]
        max_streams: Option<usize>,
        /// Abort a publish whose sustained bitrate exceeds this many kbit/s.
        #[arg(long)]
        max_bitrate_kbps: Option<u64>,
        /// Refuse a second publisher on a key that is already live (default: replace it).
        #[arg(long)]
        reject_concurrent: bool,
        /// Limits for one stream key, replacing the global ones for it:
        /// `KEY:idle_timeout=30,max_duration=3600,max_bitrate_kbps=20000,max_bytes=1000000000`
        /// (any subset; seconds, kbit/s, bytes). Repeatable.
        #[arg(long = "key-limit", value_parser = parse_key_limit)]
        key_limits: Vec<(String, tpt_kinetix_stream::KeyLimits)>,
        /// PEM certificate chain: serve HTTPS / `wss://` (and RTMPS with `--rtmp-port`) instead of plain
        /// HTTP / `ws://` / RTMP. Needs `--tls-key` and a build with the `tls` feature.
        #[arg(long, requires = "tls_key")]
        tls_cert: Option<std::path::PathBuf>,
        /// PEM private key for `--tls-cert`.
        #[arg(long, requires = "tls_cert")]
        tls_key: Option<std::path::PathBuf>,
        /// Record every publish under this directory; the recording plays at
        /// `/<key>/dvr/master.m3u8` during and after the publish.
        #[arg(long)]
        record_dir: Option<std::path::PathBuf>,
        /// Rolling DVR depth in seconds: older recorded segments are deleted (default: keep all).
        #[arg(long, requires = "record_dir")]
        record_depth_secs: Option<f64>,
        /// Recorded generations kept per stream key (default: keep all).
        #[arg(long, requires = "record_dir")]
        keep_generations: Option<usize>,
        /// Recorded megabytes kept per stream: the oldest segments are deleted beyond it (default: keep all).
        #[arg(long, requires = "record_dir")]
        record_max_mb: Option<u64>,
        /// WHIP (WebRTC) publishers: an address to advertise as an ICE candidate (repeatable;
        /// default: loopback and the primary address). Needs a build with `--features whip`;
        /// publishers POST an SDP offer to `/whip/<key>`.
        #[arg(long = "whip-candidate-ip")]
        whip_candidate_ips: Vec<std::net::IpAddr>,
        /// UDP port for WHIP media (default: a free port per session).
        #[arg(long, default_value_t = 0)]
        whip_udp_port: u16,
    },
    /// Serve an MP4 as HLS and DASH, packaged just in time (nothing is pre-processed).
    Serve {
        /// Input MP4 (path or http(s) URL).
        input: String,
        /// Port to listen on (0 picks a free one).
        #[arg(long, default_value_t = 8080)]
        port: u16,
        /// Target segment length in seconds.
        #[arg(long, default_value_t = 6.0)]
        segment_seconds: f64,
        /// Listen on all interfaces instead of localhost only.
        #[arg(long)]
        public: bool,
        /// Protect the fMP4 segments with CENC (ClearKey): the key ID, 32 hex digits.
        #[arg(long, requires = "cenc_key")]
        cenc_key_id: Option<String>,
        /// The content key for `--cenc-key-id`, 32 hex digits (AES-128).
        #[arg(long, requires = "cenc_key_id")]
        cenc_key: Option<String>,
        /// CENC scheme: `cenc` (AES-CTR), `cbcs` (AES-CBC, every block) or
        /// `cbcs-pattern` (AES-CBC, 1 block in 10, as HLS and most players expect).
        #[arg(long, default_value = "cenc")]
        cenc_scheme: String,
    },
    /// Transcode a media file (VP9 MP4 → AV1).
    Transcode {
        /// Input file path.
        #[arg(short, long)]
        input: String,
        /// Output file path.
        #[arg(short, long)]
        output: String,
        /// Output video codec (default: av1).
        #[arg(long, default_value = "av1")]
        vcodec: String,
        /// Quality (0=best, 255=worst). Default 100.
        #[arg(long, default_value_t = 100)]
        quality: u8,
        /// Speed preset (0=slowest/best, 10=fastest). Default 6.
        #[arg(long, default_value_t = 6)]
        speed: u8,
        /// Target bitrate in bits/sec (overrides quality if set).
        #[arg(long)]
        bitrate: Option<u32>,
    },
    /// Start a live streaming server (RTMP ingest → HLS output).
    Stream {
        /// RTMP bind address.
        #[arg(long, default_value = "0.0.0.0:1935")]
        rtmp_addr: String,
        /// HLS output directory.
        #[arg(long, default_value = "./hls_output")]
        hls_dir: String,
        /// HLS HTTP server bind address.
        #[arg(long, default_value = "0.0.0.0:8080")]
        http_addr: String,
        /// HLS segment duration in seconds.
        #[arg(long, default_value_t = 6)]
        segment_duration: u32,
        /// HLS playlist window size (number of segments).
        #[arg(long, default_value_t = 5)]
        window_size: usize,
    },
    /// Decode a Vision (video-for-machines) bitstream and reconstruct frames.
    ///
    /// The Vision codec's slow path (`decode_pixels`) runs the full
    /// reconstruction pipeline (intra/inter prediction, inverse transform,
    /// deblocking) and writes each frame as a PPM. The `--tensor` flag uses the
    /// fast path (`decode_tensor`) instead, printing feature-tensor stats.
    ///
    /// The input format is the raw `tpt-kinetix-vision` framing: a 16-byte
    /// sequence header followed by one or more frame packets, each a 15-byte
    /// frame header immediately followed by `payload_len` bytes of rANS payload.
    /// Use `--demo` to skip the file and run a self-contained
    /// synthesize → encode → reconstruct round-trip (no external encoder needed).
    Vision {
        /// Input vision bitstream file. Ignored when `--demo` is set.
        input: Option<PathBuf>,
        /// Output base path for reconstructed PPM frames (`<base>-<n>.ppm`).
        /// Ignored when `--tensor` is set.
        #[arg(short, long, default_value = "vision_out")]
        output: PathBuf,
        /// Use the fast tensor path instead of full pixel reconstruction.
        #[arg(long)]
        tensor: bool,
        /// Run a self-contained synthesize → encode → reconstruct demo and write
        /// the reconstructed frame (ignores `input`).
        #[arg(long)]
        demo: bool,
    },
}

/// Parses `--key-limit KEY:field=value,...` (see the flag's help).
fn parse_key_limit(arg: &str) -> Result<(String, tpt_kinetix_stream::KeyLimits), String> {
    let (key, fields) = arg
        .split_once(':')
        .ok_or("expected KEY:field=value[,field=value...]")?;
    if key.is_empty() {
        return Err("empty stream key".into());
    }
    let mut limits = tpt_kinetix_stream::KeyLimits::default();
    for field in fields.split(',').filter(|f| !f.is_empty()) {
        let (name, value) = field
            .split_once('=')
            .ok_or_else(|| format!("`{field}` is not field=value"))?;
        let secs = |v: &str| -> Result<std::time::Duration, String> {
            v.parse::<f64>()
                .ok()
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map(std::time::Duration::from_secs_f64)
                .ok_or_else(|| format!("`{v}` is not a number of seconds"))
        };
        let num = |v: &str| -> Result<u64, String> {
            v.parse::<u64>()
                .map_err(|_| format!("`{v}` is not a whole number"))
        };
        match name {
            "idle_timeout" => limits.idle_timeout = Some(secs(value)?),
            "max_duration" => limits.max_duration = Some(secs(value)?),
            "max_bitrate_kbps" => limits.max_bitrate_bps = Some(num(value)?.saturating_mul(1000)),
            "max_bytes" => limits.max_bytes = Some(num(value)?),
            other => return Err(format!("unknown limit `{other}`")),
        }
    }
    Ok((key.to_string(), limits))
}

#[tokio::main]
async fn main() -> Result<()> {
    // The remux and package summaries come from tpt-kinetix-ops at info; show them by
    // default, as the CLI always has. RUST_LOG still overrides the filter.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new("warn,tpt_kinetix_ops=info")
            }),
        )
        .without_time()
        .with_target(false)
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Probe { input, json } => probe(&input, json),
        Commands::Splat(cmd) => match cmd {
            SplatCommand::Convert {
                input,
                output,
                lossy,
                position_bits,
                attribute_bits,
            } => {
                let quant = if lossy {
                    tpt_kinetix_splat::Quantization::Lossy {
                        position_bits,
                        attribute_bits,
                    }
                } else {
                    tpt_kinetix_splat::Quantization::Lossless
                };
                splat::convert(&input, &output, quant)
            }
            SplatCommand::Probe { input } => splat::probe(&input),
        },
        Commands::Doctor { input, json } => doctor::run(&input, json),
        Commands::Sanitize {
            input,
            output,
            max_packet_bytes,
            max_packets,
            max_total_mb,
        } => tpt_kinetix_ops::remux::sanitize(
            &input,
            &output,
            tpt_kinetix_ops::remux::Limits {
                max_packet_bytes,
                max_packets,
                max_total_bytes: max_total_mb * 1024 * 1024,
            },
        ),
        Commands::Thumbnails {
            input,
            output,
            count,
            sprite_columns,
            sprite_width,
        } => thumbnails::run(
            &input,
            &output,
            count,
            sprite_columns.map(|columns| thumbnails::Sprite {
                columns,
                tile_width: sprite_width,
            }),
        ),
        Commands::Live {
            port,
            segment_seconds,
            window,
            part_seconds,
            cenc_key_id,
            cenc_key,
            cenc_scheme,
            public,
            rtmp_port,
            publish_token,
            idle_timeout,
            max_streams,
            max_bitrate_kbps,
            reject_concurrent,
            key_limits,
            tls_cert,
            tls_key,
            record_dir,
            record_depth_secs,
            keep_generations,
            record_max_mb,
            whip_candidate_ips,
            whip_udp_port,
        } => {
            let host = if public { "0.0.0.0" } else { "127.0.0.1" };
            let scheme = if tls_cert.is_some() { "https" } else { "http" };
            println!(
                "live server on {scheme}://{host}:{port}\n  publish: POST a WebM (AV1/VP9 + Opus) to /ingest/<key>\n  play   : {scheme}://{host}:{port}/<key>/master.m3u8"
            );
            let encryption = tpt_kinetix_ops::encryption_from_hex(
                cenc_key_id.as_deref(),
                cenc_key.as_deref(),
                &cenc_scheme,
            )?;
            let server = tpt_kinetix_stream::LiveServer::new(tpt_kinetix_package::LiveOptions {
                segment_seconds,
                window,
                part_seconds: (part_seconds > 0.0).then_some(part_seconds),
                encryption,
            })
            .with_policy(tpt_kinetix_stream::IngestPolicy {
                token: publish_token,
                idle_timeout: idle_timeout.map(std::time::Duration::from_secs_f64),
                max_streams,
                max_bitrate_bps: max_bitrate_kbps.map(|k| k * 1000),
                reject_concurrent,
                key_limits: key_limits.into_iter().collect(),
                ..Default::default()
            });
            let server = server.with_whip(tpt_kinetix_stream::WhipConfig {
                candidate_ips: whip_candidate_ips,
                udp_port: whip_udp_port,
            });
            #[cfg(feature = "tls")]
            let tls = match (&tls_cert, &tls_key) {
                (Some(c), Some(k)) => Some(tpt_kinetix_stream::rtmp::RtmpsIdentity {
                    cert_chain_pem: std::fs::read(c)
                        .with_context(|| format!("read {}", c.display()))?,
                    key_pem: std::fs::read(k).with_context(|| format!("read {}", k.display()))?,
                }),
                _ => None,
            };
            #[cfg(feature = "tls")]
            let server = match &tls {
                Some(id) => {
                    println!("  tls    : HTTPS / wss:// (and RTMPS)");
                    server.with_tls(id)?
                }
                None => server,
            };
            #[cfg(not(feature = "tls"))]
            if tls_cert.is_some() || tls_key.is_some() {
                anyhow::bail!("--tls-cert/--tls-key need a build with `--features tls`");
            }
            let server = match record_dir {
                Some(dir) => {
                    println!(
                        "  record : {} (play at /<key>/dvr/master.m3u8)",
                        dir.display()
                    );
                    server.with_recording_limits(
                        dir,
                        tpt_kinetix_stream::RecordingLimits {
                            max_duration: record_depth_secs.map(std::time::Duration::from_secs_f64),
                            keep_generations,
                            max_bytes: record_max_mb.map(|m| m * 1_000_000),
                        },
                    )
                }
                None => server,
            };
            if let Some(rtmp) = rtmp_port {
                println!(
                    "  rtmp   : rtmp://{host}:{rtmp}/live/<key> (Enhanced RTMP: AV1/VP9 + Opus)"
                );
                #[cfg(feature = "tls")]
                let rtmp_server = server.rtmp_server(&format!("{host}:{rtmp}"), tls.clone());
                #[cfg(not(feature = "tls"))]
                let rtmp_server = server.rtmp_server(&format!("{host}:{rtmp}"), None);
                tokio::spawn(async move {
                    if let Err(e) = rtmp_server.run().await {
                        eprintln!("RTMP server stopped: {e}");
                    }
                });
            }
            server.bind_and_serve(&format!("{host}:{port}")).await
        }
        Commands::Package {
            input,
            output,
            segment_seconds,
            cenc_key_id,
            cenc_key,
            cenc_scheme,
        } => {
            let encryption = package::cenc_from_args(cenc_key_id, cenc_key, &cenc_scheme)?;
            package::package(&input, &output, segment_seconds, encryption)
        }
        Commands::Serve {
            input,
            port,
            segment_seconds,
            public,
            cenc_key_id,
            cenc_key,
            cenc_scheme,
        } => {
            let encryption = package::cenc_from_args(cenc_key_id, cenc_key, &cenc_scheme)?;
            package::serve(&input, port, segment_seconds, public, encryption)
        }
        Commands::Remux {
            input,
            output,
            faststart,
            fragmented,
            fragment_ms,
        } => tpt_kinetix_ops::remux::remux(
            &input,
            &output,
            faststart,
            fragmented.then_some(fragment_ms),
        ),
        Commands::Transcode {
            input,
            output,
            vcodec,
            quality,
            speed,
            bitrate,
        } => transcode(&input, &output, &vcodec, quality, speed, bitrate),
        Commands::Stream {
            rtmp_addr,
            hls_dir,
            http_addr,
            segment_duration,
            window_size,
        } => {
            stream(
                &rtmp_addr,
                &hls_dir,
                &http_addr,
                segment_duration,
                window_size,
            )
            .await
        }
        Commands::Vision {
            input,
            output,
            tensor,
            demo,
        } => vision(input, &output, tensor, demo),
    }
}

/// Inspect a media container and print a summary of its tracks.
///
/// This exercises only the demux/identification path, which is fully
/// implemented today (unlike `transcode`/`stream`). The container format is
/// sniffed: MPEG-TS (0x47 sync at the 188-byte packet pitch), Matroska/WebM (the
/// EBML magic) or MP4.
fn probe(input: &std::path::Path, json: bool) -> Result<()> {
    use tpt_kinetix_demux::ReadAt;

    // `http://` / `https://` inputs are probed with range requests: only the
    // box headers and the `moov` index are fetched, never the media.
    let spec = input.to_string_lossy();
    if spec.starts_with("http://") || spec.starts_with("https://") {
        let reader = tpt_kinetix_demux::Mp4Reader::open(tpt_kinetix_demux::http::open_url(&spec))
            .with_context(|| format!("failed to probe remote MP4: {spec}"))?;
        let src = reader.index().file_len();
        let streams = reader.streams();
        let counts: Vec<Option<u64>> = (0..streams.len())
            .map(|i| Some(reader.sample_count(i) as u64))
            .collect();
        if json {
            print!(
                "{}",
                tpt_kinetix_ops::probe_json::document(
                    "mov,mp4,m4a,3gp,3g2,mj2",
                    "QuickTime / MOV",
                    tpt_kinetix_ops::probe_json::duration_of(&streams),
                    src,
                    &tpt_kinetix_ops::probe_json::streams(&streams, &counts),
                )
            );
        } else {
            print_mp4_tracks(&spec, &reader);
            let src = reader.into_source();
            println!(
                "I/O: {} HTTP request(s), {} bytes transferred",
                src.requests(),
                src.bytes_transferred()
            );
        }
        return Ok(());
    }

    let file = std::fs::File::open(input)
        .with_context(|| format!("failed to open input file: {}", input.display()))?;

    // Sniff the container from the first two TS packets' worth of bytes only.
    let len = file.len()?;
    let mut head = vec![0u8; len.min(376) as usize];
    file.read_at(0, &mut head)
        .with_context(|| format!("failed to read input file: {}", input.display()))?;

    if looks_like_mpeg_ts(&head) {
        // The TS demuxer reads the file on demand, so the probe never loads it.
        return probe_ts(input, json);
    }

    if looks_like_matroska(&head) {
        // Matroska/WebM: one streaming pass builds the frame index, then each
        // frame is a positional read. The media is never all resident.
        let reader = tpt_kinetix_demux::MkvReader::open(file)
            .with_context(|| format!("failed to parse Matroska container: {}", input.display()))?;
        if json {
            let streams = reader.streams().to_vec();
            let counts: Vec<Option<u64>> = streams
                .iter()
                .enumerate()
                .map(|(i, _)| Some(reader.samples_of(i).len() as u64))
                .collect();
            print!(
                "{}",
                tpt_kinetix_ops::probe_json::document(
                    "matroska,webm",
                    "Matroska / WebM",
                    Some(reader.duration_ms() as f64 / 1000.0),
                    len,
                    &tpt_kinetix_ops::probe_json::streams(&streams, &counts),
                )
            );
        } else {
            print_mkv_tracks(&input.display().to_string(), &reader);
        }
        return Ok(());
    }

    if looks_like_ivf(&head) {
        // IVF is a bare elementary stream: the whole buffer is the media, so it
        // is read whole like MPEG-TS above.
        let data = std::fs::read(input)
            .with_context(|| format!("failed to read input file: {}", input.display()))?;
        return probe_ivf(&data, json);
    }

    // MP4: reads the top-level box headers and the `moov` index, nothing else,
    // so probing a multi-gigabyte file costs kilobytes of I/O.
    let demuxer = tpt_kinetix_demux::Mp4Reader::open(file)
        .with_context(|| format!("failed to parse MP4 container: {}", input.display()))?;

    if json {
        let streams = demuxer.streams();
        let counts: Vec<Option<u64>> = (0..streams.len())
            .map(|i| Some(demuxer.sample_count(i) as u64))
            .collect();
        print!(
            "{}",
            tpt_kinetix_ops::probe_json::document(
                "mov,mp4,m4a,3gp,3g2,mj2",
                "QuickTime / MOV",
                tpt_kinetix_ops::probe_json::duration_of(&streams),
                len,
                &tpt_kinetix_ops::probe_json::streams(&streams, &counts),
            )
        );
    } else {
        print_mp4_tracks(&input.display().to_string(), &demuxer);
    }
    Ok(())
}

/// Prints the track summary of an indexed Matroska/WebM file.
fn print_mkv_tracks(label: &str, reader: &tpt_kinetix_demux::MkvReader<std::fs::File>) {
    println!("File: {label}");
    println!("Tracks: {}", reader.streams().len());
    for (i, s) in reader.streams().iter().enumerate() {
        let frames = reader.samples_of(i);
        let keys = frames.iter().filter(|f| f.is_key).count();
        println!(
            "  track #{i} [{:?}] codec={:?} samples={} keyframes={keys}",
            s.media_type,
            s.codec,
            frames.len(),
        );
        if s.width != 0 || s.height != 0 {
            println!("    resolution: {}x{}", s.width, s.height);
        }
        if s.channels != 0 || s.sample_rate != 0 {
            println!("    audio: {} ch, {} Hz", s.channels, s.sample_rate);
        }
        if !s.extradata.is_empty() {
            println!("    codec config: {} bytes", s.extradata.len());
        }
        if let Some(lang) = &s.language {
            println!("    language: {lang}");
        }
    }
    println!("Frames: {}", reader.sample_count());
    println!("Duration: {:.3}s", reader.duration_ms() as f64 / 1000.0);
}

/// Matroska sniff: the EBML magic `1A 45 DF A3`.
fn looks_like_matroska(data: &[u8]) -> bool {
    data.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

fn looks_like_ivf(data: &[u8]) -> bool {
    data.starts_with(b"DKIF")
}

/// Prints the per-track summary shared by local and remote MP4 probes.
fn print_mp4_tracks<S: tpt_kinetix_demux::ReadAt>(
    label: &str,
    reader: &tpt_kinetix_demux::Mp4Reader<S>,
) {
    let tracks = reader.tracks();
    let streams = reader.streams();
    println!("File: {label}");
    println!("Tracks: {}", tracks.len());

    for (i, track) in tracks.iter().enumerate() {
        let codec = track
            .codec
            .map(|c| format!("{c:?}"))
            .unwrap_or_else(|| "unknown".to_string());
        // From the stream info so fragmented files (empty `mdhd` duration and
        // sample tables) report their real length and sample count.
        let duration_s = streams[i].duration_seconds().unwrap_or(0.0);
        println!(
            "  track #{id} [{media:?}] codec={codec} samples={samples} duration={dur:.3}s",
            id = track.track_id,
            media = track.media_type,
            codec = codec,
            samples = reader.sample_count(i),
            dur = duration_s,
        );
        if track.width != 0 || track.height != 0 {
            println!("    resolution: {}x{}", track.width, track.height);
        }
        if track.channels != 0 || track.sample_rate != 0 {
            println!(
                "    audio: {} ch, {} Hz{}",
                track.channels,
                track.sample_rate,
                if track.bits_per_sample != 0 {
                    format!(", {}-bit", track.bits_per_sample)
                } else {
                    String::new()
                }
            );
        }
        if !track.extradata.is_empty() {
            println!("    codec config: {} bytes", track.extradata.len());
        }
        if let Some(lang) = &track.language {
            println!("    language: {lang}");
        }

        if let Some(caps) = decoder_capabilities_for(track.codec) {
            let status = if caps.pixel_exact {
                "pixel-exact"
            } else {
                "NOT pixel-exact (placeholder output)"
            };
            println!("    decoder: {status} — {}", caps.notes);
        }
    }
}

/// Heuristic container sniff: 0x47 sync byte at offset 0, confirmed by the
/// next packet's sync byte when the file is longer than two packets.
fn looks_like_mpeg_ts(data: &[u8]) -> bool {
    data.len() >= 188 && data[0] == 0x47 && (data.len() < 376 || data[188] == 0x47)
}

/// Inspect an MPEG-TS stream and print its programs, streams, and a
/// per-PID packet summary.
fn probe_ts(input: &std::path::Path, json: bool) -> Result<()> {
    let file = std::fs::File::open(input)
        .with_context(|| format!("failed to open input file: {}", input.display()))?;
    let mut demuxer = tpt_kinetix_demux::TsDemuxer::from_reader(file)
        .with_context(|| format!("failed to parse MPEG-TS stream: {}", input.display()))?;

    println!("File: {}", input.display());
    println!("Format: MPEG-TS");
    for program in demuxer.programs() {
        println!(
            "  program #{num}: PMT PID {pmt:#06x}, PCR PID {pcr}",
            num = program.program_number,
            pmt = program.pmt_pid,
            pcr = program
                .pcr_pid
                .map(|p| format!("{p:#06x}"))
                .unwrap_or_else(|| "none".into()),
        );
    }
    println!("Streams: {}", demuxer.streams().len());
    for stream in demuxer.streams() {
        let codec = stream
            .codec
            .map(|c| c.name().to_string())
            .unwrap_or_else(|| "unknown".to_string());
        println!(
            "  pid {pid:#06x} [{media:?}] codec={codec} stream_type={st:#04x}{}",
            if stream.is_pcr { " [PCR]" } else { "" },
            pid = stream.pid,
            media = stream.media_type,
            st = stream.stream_type,
        );
        if let Some(caps) = decoder_capabilities_for(stream.codec) {
            let status = if caps.pixel_exact {
                "pixel-exact"
            } else {
                "NOT pixel-exact (placeholder output)"
            };
            println!("    decoder: {status} — {}", caps.notes);
        }
    }

    // Walk the packets for a per-PID summary (count, PTS range, key frames).
    #[derive(Default)]
    struct Summary {
        packets: usize,
        key_frames: usize,
        first_pts_ms: Option<i64>,
        last_pts_ms: Option<i64>,
    }
    let mut summaries: std::collections::BTreeMap<u32, Summary> = Default::default();
    while let Some(pkt) = demuxer.read_packet()? {
        let s = summaries.entry(pkt.stream_index).or_default();
        s.packets += 1;
        if pkt.is_key_frame {
            s.key_frames += 1;
        }
        if let Some(ms) = pkt.pts.as_millis() {
            s.first_pts_ms.get_or_insert(ms);
            s.last_pts_ms = Some(ms);
        }
    }
    for (pid, s) in &summaries {
        let range = match (s.first_pts_ms, s.last_pts_ms) {
            (Some(first), Some(last)) => format!("pts {first}..{last} ms"),
            _ => "pts unknown".to_string(),
        };
        if !json {
            println!(
                "  pid {pid:#06x}: {n} packets, {range}, {keys} key frames",
                n = s.packets,
                keys = s.key_frames,
            );
        }
    }

    if json {
        // The same per-PID summary, as ffprobe-shaped stream objects. `TsStream`
        // carries only the essentials, so build a `StreamInfo` per PID.
        let infos: Vec<tpt_kinetix_core::stream::StreamInfo> = demuxer
            .streams()
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut info = tpt_kinetix_core::stream::StreamInfo::new(
                    i as u32,
                    s.codec
                        .unwrap_or(tpt_kinetix_core::codec::CodecId::Unknown(*b"none")),
                    90_000,
                );
                info.media_type = s.media_type;
                info
            })
            .collect();
        let counts: Vec<Option<u64>> = demuxer
            .streams()
            .iter()
            .map(|s| summaries.get(&u32::from(s.pid)).map(|x| x.packets as u64))
            .collect();
        let duration = summaries
            .values()
            .filter_map(|s| s.last_pts_ms)
            .max()
            .map(|ms| ms as f64 / 1000.0);
        print!(
            "{}",
            tpt_kinetix_ops::probe_json::document(
                "mpegts",
                "MPEG-TS",
                duration,
                std::fs::metadata(input).map(|m| m.len()).unwrap_or(0),
                &tpt_kinetix_ops::probe_json::streams(&infos, &counts),
            )
        );
    }

    Ok(())
}

/// Inspects an IVF (bare AV1/VP9) file: one video track, and the frame count.
fn probe_ivf(data: &[u8], json: bool) -> Result<()> {
    let demuxer = tpt_kinetix_demux::IvfDemuxer::new(data.to_vec())
        .with_context(|| "failed to parse IVF file")?;
    let info = demuxer.stream_info().clone();
    let frames = demuxer.frame_count() as u64;
    if json {
        print!(
            "{}",
            tpt_kinetix_ops::probe_json::document(
                "ivf",
                "IVF (raw AV1/VP9)",
                tpt_kinetix_ops::probe_json::duration_of(std::slice::from_ref(&info)),
                data.len() as u64,
                &tpt_kinetix_ops::probe_json::streams(std::slice::from_ref(&info), &[Some(frames)]),
            )
        );
        return Ok(());
    }
    println!("File: <ivf>");
    println!("Format: IVF (raw {} elementary stream)", info.codec.name());
    println!("Streams: 1");
    println!(
        "  track #0 [Video] codec={:?} frames={frames} resolution={}x{} timebase=1/{}",
        info.codec, info.width, info.height, info.timescale
    );
    Ok(())
}

/// Returns the [`tpt_kinetix_core::capabilities::DecoderCapabilities`] for a given
/// codec, if a decoder exists.
fn decoder_capabilities_for(
    codec: Option<tpt_kinetix_core::codec::CodecId>,
) -> Option<tpt_kinetix_core::capabilities::DecoderCapabilities> {
    use tpt_kinetix_core::codec::CodecId;
    match codec {
        #[cfg(feature = "codec-vp9")]
        Some(CodecId::Vp9) => Some(tpt_kinetix_vp9::Vp9Decoder::new().capabilities()),
        Some(CodecId::Av1) => Some(tpt_kinetix_av1::Av1Decoder::new().capabilities()),
        _ => None,
    }
}

// ── Transcode ────────────────────────────────────────────────────────────────

fn transcode(
    input: &str,
    output: &str,
    vcodec: &str,
    quality: u8,
    speed: u8,
    bitrate: Option<u32>,
) -> Result<()> {
    let input_path = PathBuf::from(input);
    // The container is opened, not slurped: `Mp4Reader` fetches the box headers
    // and then each sample with a positional read, so a multi-gigabyte input
    // never has to be resident. `input_video_geometry` below re-opens the path
    // for the same reason (it only needs the `moov`).
    let file = std::fs::File::open(&input_path)
        .with_context(|| format!("failed to open input file: {input}"))?;

    // Probe the input once to learn the real video geometry and frame rate so the
    // output container carries correct dimensions and timing (the pipeline
    // re-derives width/height from the first decoded frame, but the muxer header
    // needs them up front).
    let (width, height, fps_num, fps_den) =
        input_video_geometry_from_path(&input_path).unwrap_or((1920, 1080, 30, 1));
    tracing::info!(width, height, fps_num, fps_den, "probed input video track");

    let rate_control = match bitrate {
        Some(bps) => {
            tracing::info!(bps, "using bitrate mode");
            tpt_kinetix_core::encode::RateControl::Bitrate {
                bits_per_second: bps,
            }
        }
        None => tpt_kinetix_core::encode::RateControl::ConstantQuality { quantizer: quality },
    };

    let geometry = VideoGeometry {
        width,
        height,
        fps_num,
        fps_den,
    };

    match vcodec {
        "av1" => transcode_to_av1(file, &input_path, output, rate_control, speed, geometry),
        _ => anyhow::bail!("unsupported output codec '{vcodec}'. Supported: av1"),
    }
}

/// Probe the input MP4 for its first video track's geometry and frame rate.
///
/// Reads the geometry from `path` without loading the file: only the box
/// headers and the `moov` index are fetched.
fn input_video_geometry_from_path(path: &std::path::Path) -> Option<(u32, u32, u32, u32)> {
    let file = std::fs::File::open(path).ok()?;
    input_video_geometry(file)
}

/// Probe the input MP4 for its first video track's geometry and frame rate.
///
/// Returns `(width, height, fps_num, fps_den)`. The frame rate is derived from
/// the track's sample count and duration scaled to a denominator of 1000, so the
/// values are always finite and never divide by zero.
fn input_video_geometry<S: tpt_kinetix_demux::ReadAt>(source: S) -> Option<(u32, u32, u32, u32)> {
    use tpt_kinetix_core::codec::MediaType;

    let demuxer = tpt_kinetix_demux::Mp4Reader::open(source).ok()?;
    let track = demuxer
        .tracks()
        .iter()
        .find(|t| t.media_type == MediaType::Video)?;

    if track.width == 0 || track.height == 0 {
        return None;
    }

    let samples = track.sample_count().max(1) as f64;
    let duration_secs = (track.duration as f64 / track.timescale.max(1) as f64).max(f64::EPSILON);
    let fps = samples / duration_secs;
    let fps_num = (fps * 1000.0).round().max(1.0) as u32;

    Some((track.width, track.height, fps_num, 1000))
}

/// Returns the [`tpt_kinetix_core::codec::CodecId`] of the first video track.
#[cfg_attr(not(feature = "codec-vp9"), allow(dead_code))]
fn input_video_codec<S: tpt_kinetix_demux::ReadAt>(
    source: S,
) -> Option<tpt_kinetix_core::codec::CodecId> {
    use tpt_kinetix_core::codec::MediaType;

    let demuxer = tpt_kinetix_demux::Mp4Reader::open(source).ok()?;
    let track = demuxer
        .tracks()
        .iter()
        .find(|t| t.media_type == MediaType::Video)?;
    track.codec
}

/// Geometry and timing of the input video track, used to size the output.
// Fields are only read on the transcode path (needs the `codec-vp9` feature).
#[cfg_attr(not(feature = "codec-vp9"), allow(dead_code))]
struct VideoGeometry {
    width: u32,
    height: u32,
    fps_num: u32,
    fps_den: u32,
}

/// Transcode MP4 input to AV1 output. Only VP9 input (royalty-free,
/// `codec-vp9`) is supported; this workspace ships no patent-encumbered decoder.
#[cfg(not(feature = "codec-vp9"))]
fn transcode_to_av1(
    _source: std::fs::File,
    _input_path: &std::path::Path,
    _output: &str,
    _rate_control: tpt_kinetix_core::encode::RateControl,
    _speed: u8,
    _geometry: VideoGeometry,
) -> Result<()> {
    anyhow::bail!(
        "transcode requires the `codec-vp9` decode feature, which is not enabled in this build"
    )
}

#[cfg(feature = "codec-vp9")]
fn transcode_to_av1(
    source: std::fs::File,
    input_path: &std::path::Path,
    output: &str,
    rate_control: tpt_kinetix_core::encode::RateControl,
    speed: u8,
    geometry: VideoGeometry,
) -> Result<()> {
    // Probing the codec needs its own handle: the file is about to be handed to the
    // pipeline, which owns it.
    let codec = std::fs::File::open(input_path)
        .ok()
        .and_then(input_video_codec);
    if codec == Some(tpt_kinetix_core::codec::CodecId::Vp9) {
        tracing::info!("input codec vp9: using the royalty-free decode path");
        return transcode_to_av1_via(
            tpt_kinetix_pipeline::Vp9DecodeStage,
            source,
            output,
            rate_control,
            speed,
            geometry,
        );
    }

    anyhow::bail!("unsupported input codec: only VP9 input can be transcoded (see PATENTS.md)")
}

#[cfg(feature = "codec-vp9")]
fn transcode_to_av1_via<S: tpt_kinetix_pipeline::Stage>(
    decode_stage: S,
    source: std::fs::File,
    output: &str,
    rate_control: tpt_kinetix_core::encode::RateControl,
    speed: u8,
    geometry: VideoGeometry,
) -> Result<()> {
    tracing::info!(output, ?rate_control, speed, "starting transcode to AV1");

    let config = tpt_kinetix_core::encode::EncodeConfig {
        width: 0,
        height: 0,
        rate_control,
        speed: tpt_kinetix_core::encode::SpeedPreset::Custom(speed),
        keyframe_interval: 240,
    };

    let (sink, packets) = tpt_kinetix_pipeline::PacketSinkStage::new();

    let pipeline = tpt_kinetix_pipeline::Pipeline::new()
        .add_stage(tpt_kinetix_pipeline::DemuxStage::new(source))
        .add_stage(decode_stage)
        .add_stage(tpt_kinetix_pipeline::EncodeStage::new(config))
        .add_stage(sink);

    tracing::info!("running transcode pipeline...");
    pipeline
        .run_to_completion()
        .map_err(|e| anyhow::anyhow!("pipeline error: {e}"))?;

    let packets = Arc::try_unwrap(packets)
        .expect("Arc still shared")
        .into_inner()
        .expect("mutex poisoned");

    tracing::info!(packet_count = packets.len(), "encoding complete");

    if packets.is_empty() {
        anyhow::bail!("no packets produced — input may not contain decodable video");
    }

    write_ivf(
        output,
        &packets,
        geometry.width,
        geometry.height,
        geometry.fps_num,
        geometry.fps_den,
    )?;

    let total_bytes: usize = packets.iter().map(|p| p.size()).sum();
    tracing::info!(
        output,
        packets = packets.len(),
        total_bytes,
        "wrote AV1 output"
    );

    Ok(())
}

// Only used by the VP9-decode → AV1 transcode path (`codec-vp9`).
#[cfg_attr(not(feature = "codec-vp9"), allow(dead_code))]
fn write_ivf(
    path: &str,
    packets: &[tpt_kinetix_core::packet::Packet],
    width: u32,
    height: u32,
    fps_num: u32,
    fps_den: u32,
) -> Result<()> {
    // The encoder can emit zero-length placeholders (e.g. the leading packet
    // before the first sequence header); they must not reach the IVF frame
    // index or every subsequent frame offset is misread.
    let packets: Vec<&tpt_kinetix_core::packet::Packet> =
        packets.iter().filter(|p| !p.data.is_empty()).collect();
    let mut out = Vec::new();

    out.extend_from_slice(b"DKIF");
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"AV01");
    // The IVF geometry fields are 16-bit. Writing the `u32`s shifted every
    // following field by two bytes, so the frame count and the rate/scale pair
    // were misread and players rejected the file ("Picture size 0x0").
    let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
        anyhow::bail!("IVF stores 16-bit geometry, but the frame is {width}x{height}");
    };
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&fps_num.to_le_bytes());
    out.extend_from_slice(&fps_den.to_le_bytes());
    out.extend_from_slice(&(packets.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for (i, pkt) in packets.iter().enumerate() {
        out.extend_from_slice(&(pkt.size() as u32).to_le_bytes());
        // IVF timestamps are in the stream's timebase (1/fps here), so the
        // frame index is the correct presentation timestamp.
        out.extend_from_slice(&(i as u64).to_le_bytes());
        out.extend_from_slice(&pkt.data);
    }

    std::fs::write(path, &out).with_context(|| format!("failed to write output file: {path}"))?;

    Ok(())
}

// ── Stream ───────────────────────────────────────────────────────────────────

async fn stream(
    rtmp_addr: &str,
    hls_dir: &str,
    http_addr: &str,
    segment_duration: u32,
    window_size: usize,
) -> Result<()> {
    tracing::info!(
        rtmp_addr,
        hls_dir,
        http_addr,
        segment_duration,
        window_size,
        "starting stream server"
    );

    let packager = Arc::new(std::sync::Mutex::new(tpt_kinetix_stream::HlsPackager::new(
        tpt_kinetix_stream::HlsConfig {
            segment_duration_secs: segment_duration,
            output_dir: hls_dir.to_string(),
            window_size,
            http_bind_addr: http_addr.to_string(),
        },
    )));

    let rtmp_server = tpt_kinetix_stream::RtmpServer::new(tpt_kinetix_stream::RtmpConfig {
        bind_addr: rtmp_addr.to_string(),
        tls: None,
    });

    let packager_for_handler = Arc::clone(&packager);
    let rtmp_server = rtmp_server.with_handler(move |event| {
        handle_rtmp_event(&packager_for_handler, event);
    });

    let hls_http = tokio::spawn({
        let output_dir = hls_dir.to_string();
        let http_addr = http_addr.to_string();
        async move {
            let serving_config = tpt_kinetix_stream::HlsConfig {
                segment_duration_secs: segment_duration,
                output_dir,
                window_size,
                http_bind_addr: http_addr,
            };
            let packager = tpt_kinetix_stream::HlsPackager::new(serving_config);
            if let Err(e) = packager.serve().await {
                tracing::error!(error = %e, "HLS HTTP server error");
            }
        }
    });

    let rtmp = tokio::spawn(async move {
        if let Err(e) = rtmp_server.run().await {
            tracing::error!(error = %e, "RTMP server error");
        }
    });

    tracing::info!(
        rtmp_addr = rtmp_addr,
        hls_http = http_addr,
        "stream servers running — press Ctrl+C to stop"
    );

    tokio::select! {
        _ = hls_http => {},
        _ = rtmp => {},
    }

    Ok(())
}

fn handle_rtmp_event(
    packager: &Arc<std::sync::Mutex<tpt_kinetix_stream::HlsPackager>>,
    event: &tpt_kinetix_stream::rtmp::server::RtmpMediaEvent,
) {
    use tpt_kinetix_stream::rtmp::server::RtmpMediaEvent;

    match event {
        RtmpMediaEvent::PublishStart {
            stream_key,
            capabilities,
        } => {
            tracing::info!(stream_key, ?capabilities, "RTMP publish started");
        }
        RtmpMediaEvent::Video { timestamp, tag } => {
            if tag.is_sequence_header() {
                tracing::debug!("received AVC sequence header (SPS/PPS)");
                return;
            }

            let pts_90khz = *timestamp as u64 * 90;
            let is_key = tag.frame_type.is_keyframe();
            let access_unit = tag.data.clone();

            tracing::debug!(
                timestamp = *timestamp,
                data_len = access_unit.len(),
                is_key,
                "received video access unit"
            );

            let mut p = packager.lock().expect("packager mutex poisoned");
            if let Err(e) = p.push_access_unit(access_unit, pts_90khz, is_key) {
                tracing::warn!(error = %e, "failed to mux HLS segment");
            }
        }
        RtmpMediaEvent::Audio { timestamp, tag } => {
            tracing::debug!(
                timestamp = *timestamp,
                is_sequence_header = tag.is_sequence_header(),
                "received audio (not yet muxed to HLS)"
            );
        }
        RtmpMediaEvent::Hdr { timestamp, hdr } => {
            tracing::debug!(
                timestamp = *timestamp,
                bytes = hdr.raw.len(),
                "received HDR metadata (not muxed to HLS)"
            );
        }
        RtmpMediaEvent::PublishStop => {
            tracing::info!("RTMP publish stopped; flushing remaining HLS segments");
            let mut p = packager.lock().expect("packager mutex poisoned");
            if let Err(e) = p.flush() {
                tracing::warn!(error = %e, "failed to flush HLS segments");
            }
        }
    }
}

// ── Vision ────────────────────────────────────────────────────────────────────

/// Decode a Vision bitstream and reconstruct its frames.
///
/// Exposes the vision codec's full reconstruction path (`decode_pixels`, the slow
/// path) through the CLI "shell" so the codec is runnable end-to-end without the
/// transcoding pipeline. With `--tensor`, the fast feature-tensor path
/// (`decode_tensor`) is used instead and only tensor stats are printed.
///
/// With `--demo`, a synthetic frame is synthesized in memory, encoded with the
/// vision encoder, then reconstructed — a self-contained round-trip that needs no
/// external encoder or input file.
fn vision(
    input: Option<PathBuf>,
    output: &std::path::Path,
    tensor: bool,
    demo: bool,
) -> Result<()> {
    use tpt_kinetix_bitstream::BitReader;
    use tpt_kinetix_core::packet::Packet;
    use tpt_kinetix_vision::{
        FrameHeader, FrameType, SequenceHeader, VisionDecoder, VisionDecoderImpl,
    };

    let mut decoder = VisionDecoderImpl::new();

    if demo {
        return vision_demo(&mut decoder, output);
    }

    let input = input
        .ok_or_else(|| anyhow::anyhow!("vision: --input is required unless --demo is given"))?;
    let data = std::fs::read(&input)
        .with_context(|| format!("failed to read input file: {}", input.display()))?;

    if data.len() < 16 {
        anyhow::bail!("vision: input too short for a 16-byte sequence header");
    }
    let mut seq_reader = BitReader::new(&data[..16]);
    let sequence = SequenceHeader::parse(&mut seq_reader)
        .map_err(|e| anyhow::anyhow!("vision: bad sequence header: {e}"))?;
    decoder.set_sequence_header(sequence);

    let mut pos = 16usize;
    let mut frame_idx = 0usize;
    let mut stats = Vec::new();
    while pos + 15 <= data.len() {
        let mut fh_reader = BitReader::new(&data[pos..pos + 15]);
        let frame_header = FrameHeader::parse(&mut fh_reader, &sequence)
            .map_err(|e| anyhow::anyhow!("vision: bad frame header at byte {pos}: {e}"))?;
        let payload_len = frame_header.payload_len as usize;
        let payload_start = pos + 15;
        let payload_end = payload_start + payload_len;
        if payload_end > data.len() {
            anyhow::bail!(
                "vision: frame #{frame_idx} payload_len {payload_len} runs past end of file"
            );
        }
        let mut packet_data = Vec::with_capacity(15 + payload_len);
        packet_data.extend_from_slice(&data[pos..pos + 15]);
        packet_data.extend_from_slice(&data[payload_start..payload_end]);

        if tensor {
            let pkt = Packet {
                pts: tpt_kinetix_core::timestamp::Timestamp::NONE,
                dts: tpt_kinetix_core::timestamp::Timestamp::NONE,
                data: packet_data,
                stream_index: 0,
                is_key_frame: frame_header.frame_type == FrameType::Key,
            };
            let t = decoder
                .decode_tensor(&pkt)
                .map_err(|e| anyhow::anyhow!("vision: decode_tensor failed: {e}"))?
                .ok_or_else(|| anyhow::anyhow!("vision: decode_tensor returned no tensor"))?;
            println!(
                "frame #{frame_idx}: tensor shape [{}, {}, {}] stride {} ({} values)",
                t.c(),
                t.h(),
                t.width(),
                t.stride,
                t.len()
            );
        } else {
            let pkt = Packet {
                pts: tpt_kinetix_core::timestamp::Timestamp::NONE,
                dts: tpt_kinetix_core::timestamp::Timestamp::NONE,
                data: packet_data,
                stream_index: 0,
                is_key_frame: frame_header.frame_type == FrameType::Key,
            };
            let vf = decoder
                .decode_pixels(&pkt)
                .map_err(|e| anyhow::anyhow!("vision: decode_pixels failed: {e}"))?
                .ok_or_else(|| anyhow::anyhow!("vision: decode_pixels returned no frame"))?;
            let path = output.with_extension(format!("frame-{frame_idx:04}.ppm"));
            write_frame_ppm(&path, &vf)?;
            stats.push((frame_idx, vf.width, vf.height));
        }

        pos = payload_end;
        frame_idx += 1;
    }

    if frame_idx == 0 {
        anyhow::bail!("vision: no frames found in input");
    }
    if tensor {
        println!("vision: decoded {frame_idx} frame tensor(s)");
    } else {
        for (i, w, h) in stats {
            println!("vision: wrote frame #{i} ({w}x{h})");
        }
    }
    Ok(())
}

/// Self-contained synthesize → encode → reconstruct round-trip demonstrating the
/// vision codec's reconstruction through the CLI shell.
fn vision_demo(decoder: &mut VisionDecoderImpl, output: &std::path::Path) -> Result<()> {
    use tpt_kinetix_vision::{encode_frame, FrameBuffer, FrameHeader, FrameType, SequenceHeader};

    let size = 64u16;
    let sequence = SequenceHeader {
        version: 1,
        max_width: size,
        max_height: size,
        chroma_present: true,
        bit_depth: 8,
        qp_precision: 0,
        max_ref_frames: 1,
        num_rans_streams: 1,
        min_block_size_log2: 3,
        max_block_size_log2: 3,
        quant_matrix_id: 0,
    };
    let frame = FrameHeader {
        frame_type: FrameType::Key,
        width: size,
        height: size,
        base_qp: 0,
        ref_frame_count: 0,
        output_mode: 2,
        payload_len: 0,
    };

    let n = size as usize;
    let mut luma = vec![0u8; n * n];
    let mut cb = vec![0u8; (n / 2) * (n / 2)];
    let mut cr = vec![0u8; (n / 2) * (n / 2)];
    for y in 0..n {
        for x in 0..n {
            luma[y * n + x] = ((x + y) * 2) as u8;
            let (cx, cy) = (x / 2, y / 2);
            cb[cy * (n / 2) + cx] = (x * 2) as u8;
            cr[cy * (n / 2) + cx] = (y * 2) as u8;
        }
    }

    let src = FrameBuffer::from_yuv420(size as u32, size as u32, luma, cb, cr)
        .map_err(|e| anyhow::anyhow!("vision demo: bad source buffer: {e}"))?;
    let payload = encode_frame(&sequence, &frame, &src, None)
        .map_err(|e| anyhow::anyhow!("vision demo: encode failed: {e}"))?;

    // The frame header must advertise the real rANS payload length so any reader
    // (including the file path below) can frame the packet correctly.
    let frame = FrameHeader {
        payload_len: payload.len() as u32,
        ..frame
    };

    let header_bytes = frame.to_bytes();
    let mut packet_data = Vec::with_capacity(header_bytes.len() + payload.len());
    packet_data.extend_from_slice(&header_bytes);
    packet_data.extend_from_slice(&payload);

    // Persist the raw stream (sequence header + frame packet) so it can be fed
    // back through the file-read path (`vision --input`) as a round-trip check.
    let mut raw_stream = Vec::with_capacity(16 + packet_data.len());
    raw_stream.extend_from_slice(&sequence.to_bytes());
    raw_stream.extend_from_slice(&packet_data);
    let dump_path = output.with_extension("vision");
    std::fs::write(&dump_path, &raw_stream)
        .with_context(|| format!("failed to write {}", dump_path.display()))?;

    decoder.set_sequence_header(sequence);

    let pkt = tpt_kinetix_core::packet::Packet {
        pts: tpt_kinetix_core::timestamp::Timestamp::NONE,
        dts: tpt_kinetix_core::timestamp::Timestamp::NONE,
        data: packet_data,
        stream_index: 0,
        is_key_frame: true,
    };

    let vf = decoder
        .decode_pixels(&pkt)
        .map_err(|e| anyhow::anyhow!("vision demo: decode_pixels failed: {e}"))?
        .ok_or_else(|| anyhow::anyhow!("vision demo: decode_pixels returned no frame"))?;

    let path = output.with_extension("ppm");
    write_frame_ppm(&path, &vf)?;
    println!(
        "vision demo: reconstructed {}x{} frame -> {} (raw stream: {})",
        vf.width,
        vf.height,
        path.display(),
        dump_path.display()
    );
    Ok(())
}

/// Write a `VideoFrame` (YUV420p planar) as a P6 PPM (RGB) file.
fn write_frame_ppm(path: &std::path::Path, vf: &tpt_kinetix_core::frame::VideoFrame) -> Result<()> {
    let w = vf.width as usize;
    let h = vf.height as usize;
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    let expected = w * h + 2 * cw * ch;
    if vf.data.len() < expected {
        anyhow::bail!(
            "vision: frame data {} bytes < expected {} for {}x{} YUV420p",
            vf.data.len(),
            expected,
            w,
            h
        );
    }
    let luma = &vf.data[..w * h];
    let cb = &vf.data[w * h..w * h + cw * ch];
    let cr = &vf.data[w * h + cw * ch..w * h + 2 * cw * ch];

    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for y in 0..h {
        for x in 0..w {
            let yv = luma[y * w + x] as f32;
            let (cx, cy) = ((x >> 1).min(cw - 1), (y >> 1).min(ch - 1));
            let cbp = cb[cy * cw + cx] as f32 - 128.0;
            let crp = cr[cy * cw + cx] as f32 - 128.0;
            let r = (yv + 1.402 * crp).clamp(0.0, 255.0);
            let g = (yv - 0.344136 * cbp - 0.714136 * crp).clamp(0.0, 255.0);
            let b = (yv + 1.772 * cbp).clamp(0.0, 255.0);
            out.push(r as u8);
            out.push(g as u8);
            out.push(b as u8);
        }
    }
    std::fs::write(path, &out).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod key_limit_tests {
    use super::parse_key_limit;
    use std::time::Duration;

    #[test]
    fn parses_any_subset_of_limits() {
        let (key, l) =
            parse_key_limit("studio:idle_timeout=2.5,max_bitrate_kbps=20000,max_bytes=99").unwrap();
        assert_eq!(key, "studio");
        assert_eq!(l.idle_timeout, Some(Duration::from_millis(2500)));
        assert_eq!(l.max_bitrate_bps, Some(20_000_000));
        assert_eq!(l.max_bytes, Some(99));
        assert_eq!(l.max_duration, None);
    }

    #[test]
    fn rejects_malformed_input() {
        for bad in [
            "nokey",
            ":max_bytes=1",
            "k:max_bytes",
            "k:max_bytes=x",
            "k:bogus=1",
            "k:idle_timeout=-1",
        ] {
            assert!(parse_key_limit(bad).is_err(), "{bad}");
        }
    }
}
