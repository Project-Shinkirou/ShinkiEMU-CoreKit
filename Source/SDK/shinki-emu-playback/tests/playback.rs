use shinki_emu_playback::worker::Worker;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
#[test]
fn full_queue_shutdown() {
    let (release, gate) = mpsc::channel();
    let finished = Arc::new(AtomicBool::new(false));
    let f = finished.clone();
    let w = Worker::start(
        "full",
        1,
        move |rx| {
            gate.recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
            assert_eq!(rx.recv().unwrap(), 1);
            Ok(())
        },
        move |ok| f.store(ok, Ordering::Release),
        move || {
            let _ = release.send(());
            0
        },
    )
    .unwrap();
    w.try_send(1).unwrap();
    assert!(matches!(w.try_send(2), Err(mpsc::TrySendError::Full(2))));
    assert!(w.stop());
    assert!(finished.load(Ordering::Acquire));
}
#[test]
fn drop_wakes_idle_worker() {
    let (send, recv) = mpsc::channel();
    let worker = Worker::start(
        "idle",
        2,
        |rx| {
            assert_eq!(rx.recv().unwrap(), 42);
            Ok(())
        },
        move |ok| send.send(ok).unwrap(),
        || 42,
    )
    .unwrap();
    drop(worker);
    assert!(recv.try_recv().unwrap());
}
#[test]
fn panic_is_reported() {
    let (send, recv) = mpsc::channel();
    let worker = Worker::start(
        "panic",
        1,
        |_| panic!("test"),
        move |ok| send.send(ok).unwrap(),
        || (),
    )
    .unwrap();
    assert!(!worker.stop());
    assert!(!recv.try_recv().unwrap());
}
#[cfg(all(feature = "audio", not(feature = "device")))]
#[test]
fn mock_output_replaces_and_stops() {
    use kira::{Frame, Tween, sound::static_sound::StaticSoundData};
    use shinki_emu_playback::audio::Channels;
    let mut channels = Channels::default();
    let pcm = StaticSoundData {
        sample_rate: 44100,
        frames: vec![Frame::ZERO; 4410].into(),
        settings: Default::default(),
        slice: None,
    };
    assert!(!channels.playing(0));
    assert!(channels.replace(0, pcm.clone()).unwrap().is_none());
    assert!(channels.playing(0));
    channels.set_mono(true);
    channels.volume(0, kira::Decibels(-6.), Tween::default());
    channels.pause_channel(0, true, Tween::default());
    channels.pause(false, Tween::default());
    let mut old = channels.replace(0, pcm.clone()).unwrap().unwrap();
    old.stop(Tween::default());
    channels.replace(1, pcm).unwrap();
    channels.stop(0, Tween::default());
    assert!(!channels.playing(0));
    assert!(channels.playing(1));
    channels.stop_all(Tween::default());
    assert!(!channels.playing(1));
}
