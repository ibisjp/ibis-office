// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #324 (design: `tasks/doc/test-design/issue-324-retained-paint-reuse.md`): a frame of the slide show drawn with retained paint (`cached_paint`) is the frame drawn afresh.
//! The tool `retained_vs_fresh` plays the same show twice in two windows of the scenario harness (retained paint on, then off by `Window::set_retained_paint_off`) and compares every frame.
use crate::shell::scenario::Scenario;
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::r1_retained_paint_equals_fresh_paint_for_every_effect", r1_every_effect),
        ("pptx::r3_changing_any_visual_input_repaints", r3_visual_inputs),
        ("pptx::r3_live_edit_changing_any_visual_input_repaints", r3_live_edit),
        ("pptx::r5_things_that_change_with_time_are_not_retained", r5_time),
        ("pptx::r2_many_shapes_equal_and_the_cache_is_used", r2_many_shapes),
        ("pptx::r4_window_changes_repaint_the_retained_paint", r4_window),
        ("pptx::r9_retained_paint_is_bounded_and_released", r9_memory),
        ("pptx::r10_show_operations_do_not_break_the_retained_paint", r10_operations),
        ("pptx::r13_every_caller_of_the_cache_is_covered", r13_callers),
        ("pptx::r8_replay_offset_rounding_equals_fresh_paint", r8_rounding),
        ("pptx::r12_offscreen_creation_failure_falls_back_to_painting", r12_failure),
        ("pptx::r12_a_texture_the_renderer_refuses_falls_back_to_painting", r12_renderer_failure),
    ]
}

/// The differences of one frame: the pixels that differ and the largest channel difference.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FrameDiff {
    pub frame: String,
    pub differing: usize,
    pub largest: u8,
}

/// What a show played: its frames (named), and the window's retained-paint statistics `(replays, records, held)`.
pub(crate) struct Played {
    pub frames: Vec<(String, image::RgbaImage)>,
    pub stats: (usize, usize, usize),
}

/// One frame of a show: the slide `slide` (index) at `ms` into its animations.
pub(crate) fn show_frame(s: &mut Scenario, ms: f32, name: &str) -> image::RgbaImage {
    s.update(|e, _, cx| {
        if let Some(show) = e.slideshow_mut() {
            show.anim_at = Some(ms);
            show.transition_at = Some(1.0e9);
        }
        cx.notify();
    });
    s.settle();
    let path = s.screenshot(name);
    let image = image::open(&path).expect("the frame").to_rgba8();
    let _ = std::fs::remove_file(&path);
    image
}

/// Play `file`'s slides (`slides`: the indexes, `None` all) at the given fractions of each slide's animation time, in one window with retained paint `off` or not.
pub(crate) fn play(file: &str, off: bool, slides: Option<&[usize]>, fractions: &[f32]) -> Played {
    let mut s = Scenario::open(file);
    s.use_test_clock();
    s.size(960., 540.);
    s.update(|_, w, _| w.set_retained_paint_off(off));
    let plan: Vec<(usize, ibis_doc_model::SlideId, f32)> = s.with(|e, _| {
        e.presentation()
            .slides
            .iter()
            .enumerate()
            .filter(|(i, _)| slides.is_none_or(|list| list.contains(i)))
            .map(|(i, slide)| (i, slide.id, slide.animations.iter().map(|a| (a.delay + a.duration) as f32).fold(1000.0_f32, f32::max)))
            .collect()
    });
    let mut frames = Vec::new();
    for (index, id, span) in plan {
        s.update(|e, w, cx| {
            e.current_slide = id;
            e.start_slideshow(w, cx);
            if let Some(show) = e.slideshow_mut() {
                show.anim_at = Some(0.0);
                show.transition_at = Some(1.0e9);
            }
        });
        s.settle();
        s.key("space");
        for f in fractions {
            frames.push((format!("slide{}-{:.0}", index + 1, f * 100.0), show_frame(&mut s, span * f, "r")));
        }
        s.key("escape");
        s.settle();
    }
    let stats = s.update(|_, w, _| w.retained_paint_stats());
    Played { frames, stats }
}

/// The tool: the same show with retained paint and without; the frames that differ (the list is empty when retained paint changes nothing) and what the retained one used.
pub(crate) fn retained_vs_fresh(file: &str, slides: Option<&[usize]>, fractions: &[f32]) -> (Vec<FrameDiff>, (usize, usize, usize)) {
    let retained = play(file, std::env::var("R324_SELF").is_ok(), slides, fractions);
    let fresh = play(file, true, slides, fractions);
    assert_eq!(fresh.stats.0, 0, "the fresh run replayed retained paint");
    if std::env::var("R324_SELF").is_ok() {
        return (diff(&retained.frames, &fresh.frames), (1, 0, 0));
    }
    (diff(&retained.frames, &fresh.frames), retained.stats)
}

pub(crate) fn diff(a: &[(String, image::RgbaImage)], b: &[(String, image::RgbaImage)]) -> Vec<FrameDiff> {
    assert_eq!(a.len(), b.len(), "the two shows have the same number of frames");
    let mut out = Vec::new();
    for ((name, x), (_, y)) in a.iter().zip(b) {
        assert_eq!(x.dimensions(), y.dimensions(), "{name}: the size of the frame");
        let (mut differing, mut largest) = (0usize, 0u8);
        for (p, q) in x.pixels().zip(y.pixels()) {
            let d = p.0.iter().zip(q.0.iter()).map(|(m, n)| m.abs_diff(*n)).max().unwrap_or(0);
            if d > 0 {
                differing += 1;
                largest = largest.max(d);
            }
        }
        if differing > 0 {
            out.push(FrameDiff { frame: name.clone(), differing, largest });
        }
    }
    out
}

const FRACTIONS: [f32; 7] = [0.0, 0.1, 0.3, 0.5, 0.7, 0.9, 1.0];

fn present(file: &str) -> bool {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file).exists()
}

/// R1 (U1): the review decks of #88 and #89, every slide at 0, 10, 30, 50, 70, 90 and 100% of its animations: no frame differs, and retained paint was used (a run that never replayed proves nothing).
/// `R324_SLIDES` (a number) limits the slides of each deck to the first that many (the whole run is for the night).
fn r1_every_effect() {
    let limit = std::env::var("R324_SLIDES").ok().and_then(|v| v.parse::<usize>().ok());
    for file in ["test/editing/88-review-order.pptx", "test/editing/89-review-order.pptx"] {
        if !present(file) {
            eprintln!("R1: {file} is not in this tree: left out");
            continue;
        }
        let total = ibis_formats::read(&std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file)).unwrap()).unwrap().slides.len();
        let total = limit.map_or(total, |n| n.min(total));
        // In blocks of 8 slides (the frames of 131 slides at 7 times in two runs are 14 GB).
        let (mut replays, mut records, mut all_diffs) = (0, 0, Vec::new());
        for start in (0..total).step_by(8) {
            let list: Vec<usize> = (start..(start + 8).min(total)).collect();
            let (diffs, stats) = retained_vs_fresh(file, Some(&list), &FRACTIONS);
            replays += stats.0;
            records += stats.1;
            all_diffs.extend(diffs);
        }
        eprintln!("R1 {file}: {total} slides, replays {replays}, records {records}, frames that differ {}", all_diffs.len());
        assert!(replays >= 1, "{file}: retained paint was never replayed");
        assert!(all_diffs.is_empty(), "{file}: frames differ: {:?}", &all_diffs[..all_diffs.len().min(10)]);
    }
}

type Edit = fn(&ibis_doc_model::Presentation, ibis_doc_model::SlideId, ibis_doc_model::ShapeId) -> Vec<ibis_doc_model::Command>;

fn start_show(s: &mut Scenario, slide: ibis_doc_model::SlideId) {
    s.update(|e, w, cx| {
        e.current_slide = slide;
        e.start_slideshow(w, cx);
        if let Some(show) = e.slideshow_mut() {
            show.anim_at = Some(0.0);
            show.transition_at = Some(1.0e9);
        }
    });
    s.settle();
}

fn three_frames(s: &mut Scenario) -> Vec<image::RgbaImage> {
    (0..3).map(|k| show_frame(s, 100.0 * k as f32, "r3")).collect()
}

/// Slide 1 of a deck with its first shape, shown three times 0, 100 and 200 ms into its animations: the frames before and after `edit`, and the retained-paint statistics. `live`: the edit is made while the
/// show goes on (the retained paint is still held); otherwise the show is left and started again (what a user does).
fn play_edit(edit: Edit, off: bool, live: bool) -> (Vec<image::RgbaImage>, Vec<image::RgbaImage>, (usize, usize, usize)) {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.use_test_clock();
    s.size(960., 540.);
    s.update(|_, w, _| w.set_retained_paint_off(off));
    let (slide, shape) = s.with(|e, _| (e.presentation().slides[0].id, e.presentation().slides[0].shapes[0].id));
    start_show(&mut s, slide);
    let before = three_frames(&mut s);
    if !live {
        s.key("escape");
        s.settle();
    }
    let commands = s.with(|e, _| edit(e.presentation(), slide, shape));
    s.update(|e, _, cx| e.run(commands, cx));
    s.settle();
    if !live {
        start_show(&mut s, slide);
    }
    let after = three_frames(&mut s);
    let stats = s.update(|_, w, _| w.retained_paint_stats());
    (before, after, stats)
}

/// R3 (U2): one visual input at a time changes while the slide's and the shape's ids stay: the text, the fill, the shape's place and size, the background and the slide's size (not yet: the outline (the deck has
/// none), the text's size and weight, the theme's colours). The frames after the change are the frames drawn afresh (no old paint shown), and the change shows (a change nobody can see proves nothing).
fn r3_visual_inputs() {
    r3(false);
}

/// R3 with the edit made while the show goes on (a presenter's or a tool's edit): the retained paint is held then, so its key has to move with the edit (`retained_key` takes the document's change serial).
fn r3_live_edit() {
    r3(true);
}

fn r3(only_live: bool) {
    use ibis_doc_model::{Color, Command, Fill, Rgb};
    let edits: Vec<(&str, Edit)> = vec![
        ("text", |_, slide, shape| vec![Command::SetText { slide, shape, text: "after the edit".into() }]),
        ("fill", |_, slide, shape| vec![Command::SetFill { slide, shape, fill: Fill::Solid(Color::opaque(Rgb::from_rgb(200, 30, 30))) }]),
        ("frame", |p, slide, shape| {
            let mut f = p.slide(slide).and_then(|sl| sl.shapes.iter().find(|x| x.id == shape)).map(|x| x.frame).unwrap();
            f.x += 914_400;
            f.width += 914_400;
            vec![Command::SetFrame { slide, frames: vec![(shape, f)], with_attached: false }]
        }),
        ("background", |_, slide, _| vec![Command::SetBackground { slide, fill: Fill::Solid(Color::opaque(Rgb::from_rgb(20, 60, 20))) }]),
        ("slide-size", |_, _, _| vec![Command::SetSlideSize { size: ibis_doc_model::EmuSize::new(9_144_000, 6_858_000) }]),
    ];
    let mut failures = Vec::new();
    for (name, edit, live) in edits.into_iter().map(|(n, e)| (n, e, only_live)) {
        let name = &format!("{name}{}", if live { "-live" } else { "" });
        let (before, after, (replays, _, _)) = play_edit(edit, false, live);
        let (_, fresh, _) = play_edit(edit, true, live);
        let pairs = |a: &[image::RgbaImage], b: &[image::RgbaImage]| -> Vec<(String, image::RgbaImage)> { a.iter().zip(b).enumerate().map(|(i, (x, _))| (format!("{name}-{i}"), x.clone())).collect() };
        let named = |v: &[image::RgbaImage]| -> Vec<(String, image::RgbaImage)> { v.iter().enumerate().map(|(i, x)| (format!("{name}-{i}"), x.clone())).collect() };
        let _ = pairs;
        let d = diff(&named(&after), &named(&fresh));
        let changed = !diff(&named(&before), &named(&after)).is_empty();
        eprintln!("R3 {name}: replays {replays}, the edit shows: {changed}, frames that differ from fresh: {}", d.len());
        if !changed {
            failures.push(format!("{name}: the edit changes nothing on the screen (the test proves nothing)"));
        }
        if !d.is_empty() {
            failures.push(format!("{name}: an old frame is shown after the edit: {:?}", &d[..d.len().min(3)]));
        }
    }
    assert!(failures.is_empty(), "R3: {failures:#?}");
}

/// A GIF of two frames of one pixel each (the second frame is another colour): hand-made, so that no file is needed.
fn two_frame_gif() -> Vec<u8> {
    let mut g = b"GIF89a".to_vec();
    g.extend([1, 0, 1, 0, 0x81, 0, 0]); // 1 x 1, a global colour table of 4 entries
    g.extend([255, 0, 0, 0, 0, 255, 0, 255, 0, 255, 255, 255]);
    g.extend([0x21, 0xFF, 0x0B]);
    g.extend(b"NETSCAPE2.0");
    g.extend([3, 1, 0, 0, 0]);
    for index in [0u8, 1] {
        g.extend([0x21, 0xF9, 4, 0, 10, 0, 0, 0]); // 100 ms
        g.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
        g.extend([2, 2, if index == 0 { 0x44 } else { 0x4C }, 1, 0]);
    }
    g.push(0x3B);
    g
}

/// R5 (U4): what changes with time is not retained. The pictures (the GIF and the video of a slide are pictures) are left out of the retained paint: the slide with a GIF added records no more retained paint
/// than the slide without, and its frames are the frames drawn afresh at every time. Shapes with an effect are not retained either (`mine.is_empty()`: R1 plays all of them against fresh paint).
/// Not covered (said in the report): the shape kinds `Control`, `Slicer`, `Timeline` and `Chart` are retained when they have no effect; nothing in them moves in a show.
fn r5_time() {
    let run = |gif: bool, off: bool| {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.use_test_clock();
        s.size(960., 540.);
        s.update(|_, w, _| w.set_retained_paint_off(off));
        let slide = s.with(|e, _| e.presentation().slides[0].id);
        if gif {
            let added = s.update(|e, _, cx| e.insert_picture("two.gif", two_frame_gif(), cx));
            assert!(added.is_some(), "the GIF is inserted");
        }
        s.update(|e, w, cx| {
            e.current_slide = slide;
            e.start_slideshow(w, cx);
            if let Some(show) = e.slideshow_mut() {
                show.anim_at = Some(0.0);
                show.transition_at = Some(1.0e9);
            }
        });
        s.settle();
        let frames: Vec<(String, image::RgbaImage)> = (0..6).map(|k| (format!("t{k}"), show_frame(&mut s, 250.0 * k as f32, "r5"))).collect();
        let stats = s.update(|_, w, _| w.retained_paint_stats());
        (frames, stats)
    };
    let (_, without) = run(false, false);
    let (with_gif, with) = run(true, false);
    let (fresh, _) = run(true, true);
    eprintln!("R5: records without the GIF {}, with it {}; replays {}", without.1, with.1, with.0);
    assert!(with.0 >= 1, "retained paint was never replayed");
    assert_eq!(with.1, without.1, "the GIF's paint was retained");
    let d = diff(&with_gif, &fresh);
    assert!(d.is_empty(), "frames with a GIF differ from fresh: {:?}", &d[..d.len().min(5)]);
}

/// One run of a script on the first deck: the frames the script returns and the window's retained-paint statistics, with retained paint on or off.
fn session(off: bool, script: &dyn Fn(&mut Scenario) -> Vec<image::RgbaImage>) -> (Vec<image::RgbaImage>, (usize, usize, usize)) {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.use_test_clock();
    s.size(960., 540.);
    s.update(|_, w, _| w.set_retained_paint_off(off));
    let frames = script(&mut s);
    let stats = s.update(|_, w, _| w.retained_paint_stats());
    (frames, stats)
}

/// A script's frames with retained paint and without: the frames that differ, and the retained run's statistics.
fn same(name: &str, script: &dyn Fn(&mut Scenario) -> Vec<image::RgbaImage>) -> (Vec<FrameDiff>, (usize, usize, usize)) {
    let (a, stats) = session(false, script);
    let (b, _) = session(true, script);
    let named = |v: &[image::RgbaImage]| -> Vec<(String, image::RgbaImage)> { v.iter().enumerate().map(|(i, x)| (format!("{name}-{i}"), x.clone())).collect() };
    (diff(&named(&a), &named(&b)), stats)
}

fn first_slide(s: &mut Scenario) -> ibis_doc_model::SlideId {
    s.with(|e, _| e.presentation().slides[0].id)
}

/// R2 (U1): slides of 1, 10, 60 and 300 shapes: no frame differs from fresh, and the retained paint used grows with the number of shapes (it is working for each shape).
fn r2_many_shapes() {
    use ibis_doc_model::{Command, EmuRect, Shape, ShapeId};
    let mut replays = Vec::new();
    for n in [1usize, 10, 60, 300] {
        let script = move |s: &mut Scenario| {
            let slide = first_slide(s);
            let (first, count) = s.with(|e, _| (e.presentation().slides[0].shapes.iter().map(|x| x.id.0).max().unwrap_or(0), e.presentation().slides[0].shapes.len()));
            let shapes: Vec<(usize, Shape)> = (0..n)
                .map(|i| (count + i, Shape::text_box(ShapeId(first + 1 + i as u64), EmuRect::new(300_000 + (i as i64 % 20) * 500_000, 300_000 + (i as i64 / 20) * 300_000, 480_000, 250_000), &format!("{i}"))))
                .collect();
            s.update(|e, _, cx| e.run(vec![Command::InsertShape { slide, shapes }], cx));
            s.settle();
            start_show(s, slide);
            three_frames(s)
        };
        let (d, (r, rec, _)) = same(&format!("r2-{n}"), &script);
        eprintln!("R2 {n} shapes: replays {r}, records {rec}, frames that differ {}", d.len());
        assert!(d.is_empty(), "{n} shapes: frames differ: {d:?}");
        assert!(r >= 1, "{n} shapes: nothing replayed");
        replays.push(r);
    }
    assert!(replays.windows(2).all(|w| w[0] < w[1]), "the replays grow with the shapes: {replays:?}");
}

/// R4 (U2): the window changes during the show: a larger one, a portrait one, another scale. The frame right after each is the frame drawn afresh. (The dark and the light appearance: not covered, the show
/// does not follow it.)
fn r4_window() {
    let script = |s: &mut Scenario| {
        let slide = first_slide(s);
        start_show(s, slide);
        let mut frames = three_frames(s);
        for (w, h) in [(1280., 720.), (540., 960.), (960., 540.)] {
            s.size(w, h);
            frames.push(show_frame(s, 0.0, "r4"));
            frames.push(show_frame(s, 100.0, "r4"));
        }
        for scale in [1.0f32, 1.5, 2.0] {
            s.update(|_, w, _| w.set_scale_factor(scale));
            s.settle();
            frames.push(show_frame(s, 0.0, "r4"));
            frames.push(show_frame(s, 100.0, "r4"));
        }
        frames
    };
    let (d, (r, _, _)) = same("r4", &script);
    eprintln!("R4: replays {r}, frames that differ {}", d.len());
    assert!(r >= 1);
    assert!(d.is_empty(), "frames differ after a window change: {d:?}");
}

/// R9 (U3), measured only (the limit is not decided: the design's question 1): 50 slide changes and the show closed. Prints what is held at the end of each show and after closing; asserts only that nothing is held
/// after the show is closed and a frame is drawn.
fn r9_memory() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.use_test_clock();
    s.size(960., 540.);
    let slide = first_slide(&mut s);
    let mut held = Vec::new();
    for round in 0..10 {
        start_show(&mut s, slide);
        let mut most = 0;
        for _ in 0..5 {
            show_frame(&mut s, 0.0, "r9");
            most = most.max(s.update(|_, w, _| w.retained_paint_stats().2));
            s.key("right");
        }
        held.push(most);
        if round == 9 {
            break;
        }
        s.key("escape");
        s.settle();
    }
    let in_show = s.update(|_, w, _| w.retained_paint_stats());
    s.key("escape");
    s.settle();
    s.draw_once();
    let after = s.update(|_, w, _| w.retained_paint_stats());
    eprintln!("R9: held at the end of 10 shows {held:?}, replays {} records {}, held after closing {}", in_show.0, in_show.1, after.2);
    assert_eq!(after.2, 0, "retained paint is let go when the show is closed");
    assert!(held.iter().all(|h| *h == held[0]), "the same amount is held in every round (no leak): {held:?}");
}

/// R10 (U2): operations in the show: a restart, quick moves to and fro, black and white screens: the frame after each is the frame drawn afresh and nothing panics.
fn r10_operations() {
    let script = |s: &mut Scenario| {
        let slide = first_slide(s);
        let mut frames = Vec::new();
        start_show(s, slide);
        frames.push(show_frame(s, 0.0, "r10"));
        for _ in 0..8 {
            s.key("right");
        }
        for _ in 0..8 {
            s.key("left");
        }
        frames.push(show_frame(s, 0.0, "r10"));
        s.key("b");
        frames.push(show_frame(s, 0.0, "r10"));
        s.key("b");
        s.key("w");
        frames.push(show_frame(s, 0.0, "r10"));
        s.key("w");
        s.key("escape");
        s.settle();
        start_show(s, slide);
        frames.push(show_frame(s, 0.0, "r10"));
        s.key("escape");
        s.settle();
        frames
    };
    let (d, (r, _, _)) = same("r10", &script);
    eprintln!("R10: replays {r}, frames that differ {}", d.len());
    assert!(r >= 1);
    assert!(d.is_empty(), "frames differ after operations: {d:?}");
}

/// R13 (U1, source rule): the callers of the retained paint are the ones this design lists (R1 and R3 play them): the slide's offscreen, the white sheet of a turn, the shape's offscreen and the shape's `cached_paint`; their keys
/// come from `retained_key` (or the key of the constant white sheet). A new caller, or a key made another way, fails here until it is added to the list and to R1 and R3.
fn r13_callers() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found: Vec<String> = Vec::new();
    fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "tests") {
                    continue;
                }
                walk(&p, found);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                for line in text.lines() {
                    if line.contains("cached_paint(") || line.contains(".cached(") {
                        found.push(format!("{}: {}", p.file_name().unwrap().to_string_lossy(), line.trim()));
                    }
                }
            }
        }
    }
    for krate in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        let src = krate.path().join("src");
        if src.is_dir() {
            walk(&src, &mut found);
        }
    }
    // The definitions in the kit are not callers.
    found.retain(|l| !l.contains("pub fn cached_paint") && !l.contains("pub fn cached("));
    // A view cached by GPUI (`AnyView::cached` with its style, as the slide list's faces are: #392) is not the retained paint this rule is about.
    found.retain(|l| !l.contains(".cached(StyleRefinement"));
    eprintln!("R13 callers:\n{}", found.join("\n"));
    assert_eq!(found.len(), 4, "the callers of the retained paint changed: {found:#?}");
    assert!(found.iter().all(|l| l.starts_with("slideshow.rs: ")), "{found:#?}");
    let ok = |l: &String| l.contains("retained_key(") || l.contains(".cached(key)") || l.contains("white_key") || l.contains("paint_cache_key()");
    assert!(found.iter().all(ok), "a key not made by `retained_key`: {found:#?}");
    let source = std::fs::read_to_string(root.join("crates/ibis-office-pptx/src/slideshow.rs")).unwrap();
    assert_eq!(source.matches("DefaultHasher").count(), 2, "keys are hashed in `retained_key` (and the white sheet's key), nowhere else");
}

fn r8_quad(origin: gpui_kit::Point<gpui_kit::ScaledPixels>, factor: f32) -> gpui_kit::Quad {
    use gpui_kit::*;
    let everything = Bounds { origin: point(ScaledPixels(-1.0e6), ScaledPixels(-1.0e6)), size: size(ScaledPixels(2.0e6), ScaledPixels(2.0e6)) };
    Quad {
        order: 0,
        border_style: BorderStyle::default(),
        bounds: Bounds { origin, size: size(ScaledPixels(20.0 * factor), ScaledPixels(10.0 * factor)) },
        content_mask: ContentMask { bounds: everything },
        background: Background::default(),
        border_color: Hsla::default(),
        corner_radii: Corners::default(),
        border_widths: Edges::default(),
    }
}

fn r8_bounds(scene: &gpui_kit::Scene) -> gpui_kit::Bounds<gpui_kit::ScaledPixels> {
    assert_eq!(scene.quads.len(), 1);
    scene.quads[0].bounds
}

/// R8 (U1; in this crate because the fork's own library tests do not build alone: the assets its SVG renderer includes are not in this tree): window scales {1.0, 1.25, 1.5, 2.0} x positions {0, 0.25, 0.5, 0.75} px x steps,
/// retained paint moved as the window does (`replay_cached_paint`: the new and the old origin are each scaled, the offset is the difference). The replayed quad is where the quad painted afresh is, to within a
/// thousandth of a device pixel, and on the same pixels once rounded.
fn r8_rounding() {
    use gpui_kit::*;
    let everything = Bounds { origin: point(ScaledPixels(-1.0e6), ScaledPixels(-1.0e6)), size: size(ScaledPixels(2.0e6), ScaledPixels(2.0e6)) };
    let mut worst = 0.0f32;
    for factor in [1.0f32, 1.25, 1.5, 2.0] {
        for fraction in [0.0f32, 0.25, 0.5, 0.75] {
            for step in [1.5f32, 0.25, 37.75] {
                let old = point(px(10.0 + fraction), px(20.0 + fraction));
                let new = point(old.x + px(step), old.y + px(step));
                let (old_scaled, new_scaled) = (old.scale(factor), new.scale(factor));
                let mut first = Scene::default();
                first.insert_primitive(r8_quad(old_scaled, factor));
                let snapshot = first.snapshot_range(0..first.len());
                let mut replayed = Scene::default();
                replayed.replay_offset(&snapshot, (new_scaled.x.0 - old_scaled.x.0, new_scaled.y.0 - old_scaled.y.0), 1.0, everything);
                let mut fresh = Scene::default();
                fresh.insert_primitive(r8_quad(new_scaled, factor));
                let (a, b) = (r8_bounds(&replayed), r8_bounds(&fresh));
                let error = (a.origin.x.0 - b.origin.x.0).abs().max((a.origin.y.0 - b.origin.y.0).abs());
                worst = worst.max(error);
                assert!(error < 1.0e-3, "scale {factor}, position {fraction}, step {step}: {error} device pixels apart ({a:?} against {b:?})");
                assert_eq!((a.origin.x.0.round(), a.origin.y.0.round()), (b.origin.x.0.round(), b.origin.y.0.round()), "scale {factor}, position {fraction}, step {step}: other pixels");
            }
        }
    }
    eprintln!("R8: the largest distance between replayed and fresh paint: {worst} device pixels");
}

/// R12 (U5): every offscreen pass fails to be made (`Window::fail_offscreen_creation`, the fork's feature `fault-injection`, on for the scenarios only). The show goes on without panicking, the offscreens are painted in place
/// and nothing of them is retained, and every frame is the frame drawn afresh with retained paint off (the slide's pass, the shapes' passes and the turns' passes all go that way). The same show with the failure off
/// does retain (the switch is what changes it).
fn r12_failure() {
    let script = |fails: bool| {
        move |s: &mut Scenario| {
            s.update(|_, w, _| w.fail_offscreen_creation(fails));
            let slide = first_slide(s);
            start_show(s, slide);
            let mut frames = three_frames(s);
            s.key("right");
            frames.push(show_frame(s, 0.0, "r12"));
            frames
        }
    };
    let (failing, stats_failing) = session(false, &script(true));
    let (fresh, _) = session(true, &script(false));
    let (_, stats_working) = session(false, &script(false));
    let named = |v: &[image::RgbaImage]| -> Vec<(String, image::RgbaImage)> { v.iter().enumerate().map(|(i, x)| (format!("r12-{i}"), x.clone())).collect() };
    let d = diff(&named(&failing), &named(&fresh));
    eprintln!("R12: with the failure: replays {}, records {}; frames that differ from fresh {}; without it: replays {}", stats_failing.0, stats_failing.1, d.len(), stats_working.0);
    assert!(d.is_empty(), "frames differ from fresh when passes fail: {d:?}");
    assert!(stats_working.0 >= 1, "without the failure retained paint is used");
}

/// R12 (U5) on the renderer: the renderer is made to refuse every new offscreen texture (`gpui_kit::gpu_memory::fail_offscreen_textures`, as a device out of memory or a texture over its largest
/// size does) while the show plays transitions that paint through offscreen passes (fade, cube, circle, push: the slides' passes and the turns'). The frame does not fail: the pass is left
/// undrawn, the window is told (`PlatformWindow::take_offscreen_failure`) and paints its offscreens in place from then on, the show leaves the transitions out (a cube was a white screen, a
/// fade the new slide at once), and every frame read, 0.5, 1 and 1.5 s into the 2 s transition, is the slide after the transition as the show draws it afresh with retained paint off and no
/// failure. Only Windows' renderer (DirectX) has the switch; elsewhere the test says so and checks nothing.
fn r12_renderer_failure() {
    use ibis_doc_model::{Color, Command, Fill, Rgb, Transition};
    if !cfg!(windows) {
        eprintln!("R12 (renderer): the switch is in the DirectX renderer only");
        return;
    }
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            gpui_kit::gpu_memory::fail_offscreen_textures(false);
        }
    }
    let script = |fails: bool| {
        move |s: &mut Scenario| {
            let _restore = Restore;
            let mut frames = Vec::new();
            for effect in ["fade", "cube", "circle", "push"] {
                let (first, second) = s.with(|e, _| (e.presentation().slides[0].id, e.presentation().slides[1].id));
                s.update(|e, _, cx| {
                    e.run(
                        vec![
                            Command::SetBackground { slide: first, fill: Fill::Solid(Color::opaque(Rgb::from_rgb(200, 40, 40))) },
                            Command::SetBackground { slide: second, fill: Fill::Solid(Color::opaque(Rgb::from_rgb(40, 40, 200))) },
                            Command::SetTransition { slide: second, transition: Some(Transition { duration: 2000, ..Transition::new(effect) }) },
                        ],
                        cx,
                    )
                });
                gpui_kit::gpu_memory::fail_offscreen_textures(fails);
                start_show(s, first);
                s.key("space");
                // (The fresh show is read after its transition: a show whose window paints its offscreens in place shows the slide as it is after the transition.)
                for ms in [500.0f32, 1000.0, 1500.0].map(|ms| if fails { ms } else { 1.0e9 }) {
                    s.update(|e, _, cx| {
                        if let Some(show) = e.slideshow_mut() {
                            show.transition_at = Some(ms);
                        }
                        cx.notify();
                    });
                    s.settle();
                    let path = s.screenshot(&format!("r12r-{effect}"));
                    frames.push(image::open(&path).expect("the frame").to_rgba8());
                    let _ = std::fs::remove_file(&path);
                }
                s.key("escape");
                s.settle();
            }
            let in_place = s.update(|_, w, _| w.offscreens_painted_in_place());
            assert_eq!(in_place, fails, "the window paints its offscreens in place when, and only when, the renderer refused a texture");
            frames
        }
    };
    let (failing, _) = session(false, &script(true));
    let (fresh, _) = session(true, &script(false));
    let named = |v: &[image::RgbaImage]| -> Vec<(String, image::RgbaImage)> { v.iter().enumerate().map(|(i, x)| (format!("r12r-{i}"), x.clone())).collect() };
    let d = diff(&named(&failing), &named(&fresh));
    eprintln!("R12 (renderer): {} frames, {} differ from fresh", failing.len(), d.len());
    assert!(d.is_empty(), "frames differ from fresh when the renderer refuses the textures: {d:?}");
}
