//! Pipe-only desktop FFmpeg adapter. The host chooses the executable;
//! callers supply bytes and typed output options, never shell arguments.
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

#[derive(Clone, Copy)]
pub enum Input {
    Avi,
    H264,
    Oma,
}
#[derive(Clone, Copy)]
pub enum Output {
    Stereo16 { rate: u32 },
    Rgba { width: usize, height: usize },
}

/// Consume stdout to EOF or return an error to abort. Cancellation kills a
/// blocked child. Callers are responsible for unblocking their own callbacks.
pub fn decode<T>(
    executable: &Path,
    input: Input,
    bytes: &[u8],
    output: Output,
    cancel: &AtomicBool,
    consume: impl FnOnce(&mut dyn Read) -> io::Result<T>,
) -> io::Result<T> {
    if !executable.is_absolute() || !executable.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if cancel.load(Ordering::Acquire) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let mut command = Command::new(executable);
    let kind = match input {
        Input::Avi => "avi",
        Input::H264 => "h264",
        Input::Oma => "oma",
    };
    command.args([
        "-nostdin",
        "-loglevel",
        "error",
        "-protocol_whitelist",
        "pipe",
        "-threads",
        "2",
        "-f",
        kind,
        "-i",
        "pipe:0",
    ]);
    match output {
        Output::Stereo16 { rate } if (8000..=192000).contains(&rate) => {
            command.args(["-vn", "-ac", "2", "-ar", &rate.to_string(), "-f", "s16le"]);
        }
        Output::Rgba { width, height }
            if (1..=4096).contains(&width) && (1..=4096).contains(&height) =>
        {
            command.args([
                "-an",
                "-vf",
                &format!("scale={width}:{height}"),
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "rgba",
                "-f",
                "rawvideo",
            ]);
        }
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .arg("pipe:1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let mut stdout = child.stdout.take().expect("piped stdout");
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(bytes));
        let (done, rx) = mpsc::channel();
        let monitor = scope.spawn(move || {
            loop {
                if cancel.load(Ordering::Acquire) {
                    let _ = child.kill();
                    break;
                }
                match rx.recv_timeout(Duration::from_millis(25)) {
                    Ok(true) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    _ => {
                        let _ = child.kill();
                        break;
                    }
                }
            }
            child.wait()
        });
        // Ensure unwinding also disconnects the monitor before the scope joins.

        let result = consume(&mut stdout);
        drop(stdout);
        let _ = done.send(result.is_ok());
        let status = monitor
            .join()
            .map_err(|_| io::Error::other("FFmpeg monitor failed"))??;
        let written = writer
            .join()
            .map_err(|_| io::Error::other("FFmpeg writer failed"))?;
        if cancel.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let value = result?;
        if !status.success() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        written?;
        Ok(value)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_untrusted_paths_and_invalid_extents() {
        let run = |path: &Path, width, cancel| {
            decode(
                path,
                Input::H264,
                &[],
                Output::Rgba { width, height: 1 },
                &AtomicBool::new(cancel),
                |_| Ok(()),
            )
            .unwrap_err()
            .kind()
        };
        assert_eq!(
            run(Path::new("ffmpeg"), 1, false),
            io::ErrorKind::InvalidInput
        );
        let exe = std::env::current_exe().unwrap();
        assert_eq!(run(&exe, 0, false), io::ErrorKind::InvalidInput);
        assert_eq!(run(&exe, 1, true), io::ErrorKind::Interrupted);
    }
}
