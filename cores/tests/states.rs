//! Save states round-trip: run a game, save, run on, load, run the same stretch again; the picture,
//! the sound and the whole state must come out identical.
use retro_cores::{create, samples, Core};

fn round_trip(system: &str, rom: Vec<u8>) {
    let mut core = create(system, rom).expect("core");
    let mut audio = Vec::new();
    for _ in 0..30 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    core.set_buttons(0x11);
    let state = core.save_state();
    assert!(state.len() > 200, "{system}: state is only {} bytes", state.len());

    let run = |c: &mut Box<dyn Core>| {
        let mut sound = Vec::new();
        for i in 0..20 { c.set_buttons(if i % 2 == 0 { 0x05 } else { 0x0A }); c.run_frame(); c.take_audio(&mut sound); }
        (c.framebuffer().to_vec(), sound, c.save_state())
    };
    let first = run(&mut core);
    assert!(core.load_state(&state), "{system}: load_state refused its own state");
    assert_eq!(core.save_state(), state, "{system}: state differs right after loading it");
    let second = run(&mut core);
    assert_eq!(first.0, second.0, "{system}: the picture differs after a load");
    assert_eq!(first.1.len(), second.1.len(), "{system}: sound length differs after a load");
    assert_eq!(first.1, second.1, "{system}: the sound differs after a load");
    assert_eq!(first.2, second.2, "{system}: the state differs after a load");

    // wrong states are refused and change nothing
    let before = core.save_state();
    assert!(!core.load_state(&state[..state.len() / 2]), "{system}: a cut state loaded");
    assert!(!core.load_state(b"CSS1\x02XX\x01\x00"), "{system}: a foreign state loaded");
    assert_eq!(core.save_state(), before, "{system}: a refused state changed something");
}

#[test] fn gb() { round_trip("gb", samples::gb()); }
#[test] fn nes() { round_trip("nes", samples::nes()); }
#[test] fn gba() { round_trip("gba", samples::gba()); }
/// Master System: the sample paints the palette red; the picture must be red, states exact.
#[test] fn sms() {
    let mut core = create("sms", samples::sms()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    let fb = core.framebuffer();
    assert_eq!((core.width(), core.height()), (256, 192));
    let red = fb.chunks_exact(4).filter(|p| p[0] == 255 && p[1] == 0 && p[2] == 0).count();
    assert_eq!(red, 256 * 192, "the screen is not red: {red} of {} pixels; {}", 256 * 192, core.debug());
    round_trip("sms", samples::sms());
    round_trip("gg", samples::sms());
}

#[test] fn nds() { round_trip("nds", samples::nds()); }
/// The 3D engine (rasterised on another core): the triangle must show, and states stay exact.
#[test] fn nds_3d() {
    let mut core = create("nds", samples::nds_3d()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..8 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    let fb = core.framebuffer();
    let green = fb.chunks_exact(4).filter(|p| p[1] > 150 && p[0] < 100 && p[2] < 100).count();
    let blue = fb.chunks_exact(4).filter(|p| p[2] > 150 && p[1] < 100).count();
    assert!(green > 2000, "the triangle is not there: {green} green, {blue} blue pixels; {}", core.debug().lines().take(4).collect::<Vec<_>>().join(" | "));
    assert!(blue > 10000, "the clear colour is not there: {blue} blue pixels");
    round_trip("nds", samples::nds_3d());
}

/// PC Engine: the sample paints colour 0 red; the 256 x 240 display must be red, states exact.
#[test] fn pce() {
    let mut core = create("pce", samples::pce()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (256, 240));
    let fb = core.framebuffer();
    let red = fb.chunks_exact(4).filter(|p| p[0] == 255 && p[1] == 0 && p[2] == 0).count();
    assert_eq!(red, 256 * 240, "the screen is not red: {red} of {} pixels; {}", 256 * 240, core.debug());
    assert!(audio.len() > 1500, "a frame of sound is about 1606 values: {}", audio.len());
    round_trip("pce", samples::pce());
}

/// Neo Geo Pocket Color: the sample paints the background red; 160 x 152 must be red, states exact.
#[test] fn ngp() {
    let mut core = create("ngp", samples::ngp()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (160, 152));
    let fb = core.framebuffer();
    let red = fb.chunks_exact(4).filter(|p| p[0] == 255 && p[1] == 0 && p[2] == 0).count();
    assert_eq!(red, 160 * 152, "the screen is not red: {red} of {} pixels; {}", 160 * 152, core.debug());
    assert!(audio.len() > 1500, "a frame of sound is about 1600 values: {}", audio.len());
    round_trip("ngp", samples::ngp());
}

/// WonderSwan Color: the sample sets the background red; 224 x 144 must be red, states exact.
#[test] fn ws() {
    let mut core = create("ws", samples::ws()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (224, 144));
    let fb = core.framebuffer();
    let red = fb.chunks_exact(4).filter(|p| p[0] == 255 && p[1] == 0 && p[2] == 0).count();
    assert_eq!(red, 224 * 144, "the screen is not red: {red} of {} pixels; {}", 224 * 144, core.debug());
    assert!(audio.len() > 1000, "a frame of sound is about 1272 values: {}", audio.len());
    round_trip("ws", samples::ws());
}

/// Virtual Boy: the sample fills the left framebuffer with the brightest shade; 384 x 224 must be
/// red, states exact.
#[test] fn vb() {
    let mut core = create("vb", samples::vb()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (384, 224));
    let fb = core.framebuffer();
    let red = fb.chunks_exact(4).filter(|p| p[0] >= 250 && p[1] == 0 && p[2] == 0).count();
    assert_eq!(red, 384 * 224, "the screen is not red: {red} of {} pixels; {}", 384 * 224, core.debug());
    assert!(audio.len() > 1500, "a frame of sound is about 1910 values: {}", audio.len());
    round_trip("vb", samples::vb());
}

/// Atari 2600: the sample paints the background colour $44; every pixel of the 160 x 210 picture
/// must be that colour, states exact.
#[test] fn a26() {
    let mut core = create("a26", samples::a26()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (160, 210));
    let want = retro_cores::a26::tia::palette(0x44);
    let fb = core.framebuffer();
    let ok = fb.chunks_exact(4).filter(|p| p == &&want[..]).count();
    assert_eq!(ok, 160 * 210, "the screen is not colour $44: {ok} of {} pixels; {}", 160 * 210, core.debug());
    assert!(audio.len() > 1000, "a frame of sound is about 1600 values: {}", audio.len());
    round_trip("a26", samples::a26());
}

/// Atari 7800: the sample shows an empty display over background colour $44; every pixel of the
/// 320 x 224 picture must be that colour, states exact.
#[test] fn a78() {
    let mut core = create("a78", samples::a78()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (320, 224));
    let rgb = retro_cores::a78::maria::PALETTE[0x44];
    let want = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255];
    let fb = core.framebuffer();
    let ok = fb.chunks_exact(4).filter(|p| p == &&want[..]).count();
    assert_eq!(ok, 320 * 224, "the screen is not colour $44: {ok} of {} pixels; {}", 320 * 224, core.debug());
    assert!(audio.len() > 1000, "a frame of sound is about 1600 values: {}", audio.len());
    round_trip("a78", samples::a78());
}

/// Atari Lynx: the homebrew sample paints the screen red; 160 x 102 must be red, states exact.
#[test] fn lynx() {
    let mut core = create("lynx", samples::lynx()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (160, 102));
    let fb = core.framebuffer();
    let red = fb.chunks_exact(4).filter(|p| p[0] == 255 && p[1] == 0 && p[2] == 0).count();
    assert_eq!(red, 160 * 102, "the screen is not red: {red} of {} pixels; {}", 160 * 102, core.debug());
    assert!(audio.len() > 1000, "a frame of sound is about 1600 values: {}", audio.len());
    round_trip("lynx", samples::lynx());
}

/// Mega Drive: the sample sets colour 0 red and the display on; 320 x 224 must be red, states exact.
#[test] fn md() {
    let mut core = create("md", samples::md()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (320, 224));
    let fb = core.framebuffer();
    let want = [14 * 18, 0, 0, 255];
    let red = fb.chunks_exact(4).take(320 * 224).filter(|p| p == &&want[..]).count();
    assert_eq!(red, 320 * 224, "the screen is not red: {red} of {} pixels; {}", 320 * 224, core.debug());
    assert!(audio.len() > 1000, "a frame of sound is about 1600 values: {}", audio.len());
    round_trip("md", samples::md());
}

/// Super NES: the sample sets colour 0 red and the display on; 256 x 224 must be red, states exact.
#[test] fn snes() {
    let mut core = create("snes", samples::snes()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (256, 224));
    let fb = core.framebuffer();
    let want = [255, 0, 0, 255];
    let red = fb.chunks_exact(4).take(256 * 224).filter(|p| p == &&want[..]).count();
    assert_eq!(red, 256 * 224, "the screen is not red: {red} of {} pixels; {}", 256 * 224, core.debug());
    assert!(audio.len() > 1000, "a frame of sound is about 1600 values: {}", audio.len());
    round_trip("snes", samples::snes());
}

/// PlayStation: the sample fills VRAM red and draws a green triangle in the lower left; states exact.
#[test] fn psx() {
    let mut core = create("psx", samples::psx()).expect("core");
    let mut audio = Vec::new();
    for _ in 0..4 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    assert_eq!((core.width(), core.height()), (320, 240));
    let fb = core.framebuffer();
    let red = [255, 0, 0, 255]; let green = [0, 255, 0, 255];
    let reds = fb.chunks_exact(4).take(320 * 240).filter(|p| p == &&red[..]).count();
    let greens = fb.chunks_exact(4).take(320 * 240).filter(|p| p == &&green[..]).count();
    assert_eq!(reds + greens, 320 * 240, "other colours on screen: {}", core.debug());
    assert!((9000..10200).contains(&greens), "the triangle covers {greens} pixels, about 9600 expected; {}", core.debug());
    let px = |x: usize, y: usize| &fb[(y * 320 + x) * 4..(y * 320 + x) * 4 + 4];
    assert_eq!(px(10, 230), &green[..]); assert_eq!(px(300, 10), &red[..]); assert_eq!(px(150, 130), &red[..]);
    assert!(audio.len() > 1000, "a frame of sound is about 1600 values: {}", audio.len());
    round_trip("psx", samples::psx());
}
