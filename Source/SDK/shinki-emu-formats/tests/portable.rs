use shinki_emu_formats::{afs, psp::*};
use std::{io::Cursor, path::Path};
#[test]
fn named_archive_and_limits() {
    let mut v = vec![0; 81];
    v[..4].copy_from_slice(b"AFS\0");
    v[4] = 1;
    v[8] = 32;
    v[12] = 1;
    v[16] = 33;
    v[32] = 42;
    v[33] = b'a';
    let mut d = Cursor::new(v);
    let e = afs::index(&mut d).unwrap();
    assert_eq!(e[0].name, b"a");
    assert_eq!(e[0].read(&mut d, 1).unwrap(), [42]);
    assert!(e[0].read(&mut d, 0).is_err());
    d.get_mut()[8] = 12;
    assert!(afs::index(&mut d).is_err());
    d.get_mut()[8] = 81;
    assert!(afs::index(&mut d).is_err());
}
#[test]
fn discovery_and_clock() {
    let target = Path::new("disc/PSP_GAME/USRDIR");
    for base in ["disc", "disc/PSP_GAME", "disc/PSP_GAME/USRDIR"] {
        assert_eq!(usrdir(Path::new(base), |p| p == target).unwrap(), target);
    }
    let mut clock = FrameClock::<60>::default();
    assert_eq!(clock.frames(), 0);
    clock.restart();
    clock.freeze(true);
    let f = clock.frames();
    clock.freeze(true);
    assert_eq!(clock.frames(), f);
}
#[test]
fn edges() {
    let mut p = Pad::default();
    let bit = keyboard("Enter").unwrap() as u32;
    assert_eq!(bit, 8192);
    p.update(bit, [1, -2]);
    assert_eq!(p.pressed, bit);
    p.update(bit, [1, -2]);
    assert_eq!(p.pressed, 0);
    p.clear();
    assert_eq!(p.released, bit);
    assert_eq!(p.analog, [0, 0]);
}
