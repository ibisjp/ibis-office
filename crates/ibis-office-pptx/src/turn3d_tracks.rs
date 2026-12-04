// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The poses of the cards of スイッチ, 観覧車, 倒れる and the lift of ページめくり（単一）, fitted to PowerPoint for Windows (Microsoft 365
//! 16.0.20527; 4-colour test slides, 1280 x 720 video at 30 frames a second, 2 s transitions: `target/fbo3d/trans3d.mp4`, the right
//! options: switch r, ferris r, fallOver and pageCurlSingle with `invX`). For each video frame (every second one) the poses of the two
//! cards (six numbers each: the shift x, y, z of the card's middle in px of a 640 px slide, then its turns about x, y, z in radians, applied in
//! the order y, x, z) were found by minimising the blurred squared difference between the model's picture and the frame (a perspective
//! camera of focal length 800 px; Powell's method, then three sweeps with a smoothness term that holds each pose near the mean of its
//! neighbours), each card's brightness free. Only the frames where the card is in the picture are kept (a table row is
//! `(video frame, pose)`; the transition begins at frame 12 and lasts 60 frames; time is linear). The mean squared difference of the
//! blurred pictures (0 to 1) over the frames 12 to 72, the model against the video: switch 0.006, ferris 0.001, fallOver 0.023 (the falling slide is
//! also bent in PowerPoint; a rigid card does not show it), pageCurlSingle 0.003; the flat stand-in at four moments 0.26, 0.34, 0.12, 0.06.
//! The left options are the mirror images (x and the turns about y and z change sign).
//! `PAGE_CURL_SINGLE` rows are (video frame, shift, lift, power): see `turn3d::page_curl_single`.

pub(crate) const SWITCH_OLD: &[(f32, [f32; 6])] = &[
    (0.0, [2.0, -0.0, 0.0, -0.000, 0.009, 0.000]),
    (2.0, [2.0, -0.0, 0.0, -0.000, 0.009, 0.000]),
    (4.0, [2.0, -0.0, 0.0, -0.000, 0.009, 0.000]),
    (6.0, [2.0, -0.0, 0.0, 0.000, 0.010, -0.000]),
    (8.0, [2.0, 0.0, 0.0, 0.000, 0.010, -0.000]),
    (10.0, [2.0, 0.0, -0.0, 0.000, 0.010, -0.000]),
    (12.0, [2.0, 0.0, 0.0, -0.000, 0.006, 0.000]),
    (14.0, [5.3, 0.1, -0.7, -0.010, -0.014, 0.000]),
    (16.0, [14.9, 0.3, -0.5, -0.013, -0.022, -0.002]),
    (18.0, [33.2, -0.8, -3.9, -0.003, 0.002, 0.002]),
    (20.0, [51.2, 0.0, -5.8, 0.006, -0.069, -0.000]),
    (22.0, [74.9, 0.0, -7.4, 0.003, -0.096, -0.000]),
    (24.0, [99.6, 0.4, -10.6, -0.011, -0.143, -0.002]),
    (26.0, [130.4, 0.3, -13.4, -0.009, -0.170, -0.000]),
    (28.0, [159.2, -0.2, -17.5, 0.001, -0.182, -0.001]),
    (30.0, [190.8, -0.1, -21.5, 0.001, -0.240, 0.000]),
    (32.0, [219.0, -0.1, -26.7, 0.005, -0.266, 0.001]),
    (34.0, [246.0, -0.3, -34.3, 0.005, -0.267, 0.000]),
    (36.0, [270.0, -0.3, -37.2, 0.004, -0.304, 0.000]),
    (38.0, [288.5, -0.4, -42.2, 0.004, -0.343, 0.000]),
    (40.0, [301.6, -0.2, -43.3, 0.005, -0.364, 0.001]),
    (42.0, [310.4, 0.3, -44.7, -0.005, -0.369, 0.000]),
    (44.0, [313.7, 0.1, -53.5, -0.006, -0.383, -0.001]),
    (46.0, [307.8, 0.0, -71.6, -0.006, -0.348, -0.002]),
    (48.0, [302.3, -0.1, -86.5, 0.002, -0.316, 0.000]),
    (50.0, [287.9, -0.1, -103.3, 0.003, -0.303, -0.000]),
    (52.0, [257.8, -0.0, -104.3, 0.003, -0.309, 0.001]),
    (54.0, [228.0, -0.0, -112.3, 0.004, -0.300, 0.002]),
    (56.0, [196.0, 0.5, -124.5, -0.016, -0.224, -0.003]),
    (58.0, [163.1, 0.4, -124.0, -0.022, -0.105, 0.001]),
    (60.0, [154.9, 1.2, -126.9, -0.013, -0.014, -0.002]),
    (62.0, [162.4, 0.3, -120.0, -0.007, 0.166, -0.000]),
    (64.0, [162.3, 1.2, -107.5, 0.018, 0.281, -0.002]),
    (66.0, [152.0, -37.0, -117.8, 0.718, 0.558, -0.033]),
    (68.0, [133.3, -0.5, -120.6, 1.481, 0.758, 0.018]),
    (70.0, [117.2, 49.3, -95.9, 1.691, 0.789, 0.021]),
    (72.0, [101.8, 93.5, -70.9, 1.705, 0.772, 0.022]),
    (74.0, [94.2, 115.5, -58.4, 1.712, 0.764, 0.022]),
    (76.0, [94.2, 115.5, -58.4, 1.712, 0.764, 0.022]),
];
/// SWITCH_NEW: from the frame 30 the rows are the fit of each frame. The new slide is hidden behind the old one until the old one has moved a little (it shows first at the
/// frame 20), and the free fit of those rows turned it by up to 1.2 radians about z and back (the part in view was a few thin strips): ibisOffice's new slide spun while it came out
/// from behind the old one, and PowerPoint's does not turn (the video of `switch/r`, slide 8 of `audit-trans-3d-16x9-dur2000-720p-30fps.mp4`: its edges stay level, 2026-11-29).
/// The rows 14 to 28 are the straight path from the slide at rest (frame 12) to the pose of the frame 30, with no turn but the one about y that the row 30 has (the blurred
/// picture's error at the frames 20 to 30 is the same, 0.05 to 0.09, as with the free rows).
pub(crate) const SWITCH_NEW: &[(f32, [f32; 6])] = &[
    (14.0, [-21.2, 0.0, -17.1, 0.0, 0.026, 0.0]),
    (16.0, [-42.4, 0.0, -34.2, 0.0, 0.052, 0.0]),
    (18.0, [-63.6, 0.0, -51.3, 0.0, 0.077, 0.0]),
    (20.0, [-84.8, 0.0, -68.4, 0.0, 0.103, 0.0]),
    (22.0, [-106.0, 0.0, -85.6, 0.0, 0.129, 0.0]),
    (24.0, [-127.2, 0.0, -102.7, 0.0, 0.155, 0.0]),
    (26.0, [-148.4, 0.0, -119.8, 0.0, 0.180, 0.0]),
    (28.0, [-169.6, 0.0, -136.9, 0.0, 0.206, 0.0]),
    (30.0, [-190.8, -0.2, -154.0, 0.022, 0.232, 0.002]),
    (32.0, [-219.1, 0.7, -141.6, -0.024, 0.263, 0.007]),
    (34.0, [-246.0, 0.1, -130.9, -0.005, 0.268, -0.001]),
    (36.0, [-270.0, 0.2, -122.4, -0.003, 0.278, 0.000]),
    (38.0, [-294.4, -0.1, -121.3, -0.001, 0.286, 0.000]),
    (40.0, [-304.0, 0.0, -105.5, 0.000, 0.291, 0.000]),
    (42.0, [-316.0, -0.0, -103.7, -0.000, 0.267, -0.000]),
    (44.0, [-320.8, 0.0, -93.9, -0.000, 0.268, -0.000]),
    (46.0, [-313.7, -0.3, -86.3, -0.001, 0.285, 0.002]),
    (48.0, [-300.5, 0.8, -73.4, -0.018, 0.274, 0.002]),
    (50.0, [-280.4, 0.9, -65.4, -0.019, 0.285, 0.002]),
    (52.0, [-254.2, 0.4, -52.3, -0.016, 0.263, 0.003]),
    (54.0, [-227.3, 1.0, -47.5, -0.043, 0.228, 0.012]),
    (56.0, [-195.7, 0.9, -37.1, -0.025, 0.212, 0.003]),
    (58.0, [-162.2, 0.1, -29.6, -0.001, 0.176, -0.001]),
    (60.0, [-129.7, -0.6, -21.4, 0.021, 0.146, -0.004]),
    (62.0, [-98.0, -0.0, -17.7, 0.001, 0.114, -0.000]),
    (64.0, [-69.6, 0.2, -12.5, -0.006, 0.078, 0.000]),
    (66.0, [-43.9, -0.1, -8.5, 0.008, 0.024, -0.001]),
    (68.0, [-24.1, 0.4, -3.2, -0.014, 0.027, 0.001]),
    (70.0, [-8.7, 0.1, -2.6, -0.006, 0.017, -0.000]),
    (72.0, [-0.8, -0.1, 0.7, 0.004, 0.017, -0.001]),
    (74.0, [0.7, 0.1, -1.9, -0.001, 0.012, -0.002]),
    (76.0, [1.5, -0.0, -0.6, -0.005, 0.016, 0.000]),
];

pub(crate) const FERRIS_OLD: &[(f32, [f32; 6])] = &[
    (0.0, [2.0, -0.0, -0.0, 0.000, 0.012, -0.000]),
    (2.0, [2.0, -0.0, -0.0, 0.000, 0.012, 0.000]),
    (4.0, [1.9, -0.0, -0.0, 0.000, 0.012, 0.000]),
    (6.0, [1.7, 0.0, -0.0, 0.000, 0.012, 0.000]),
    (8.0, [1.5, 0.0, -0.0, -0.000, 0.011, 0.000]),
    (10.0, [1.0, 0.0, -0.0, -0.000, 0.008, -0.000]),
    (12.0, [-0.0, 1.7, -0.6, 0.001, 0.004, -0.001]),
    (14.0, [-0.9, 3.7, 6.1, 0.016, 0.001, -0.001]),
    (16.0, [-1.4, 10.4, 15.6, 0.042, 0.006, -0.003]),
    (18.0, [-3.2, 20.0, 30.8, 0.077, 0.009, -0.007]),
    (20.0, [-5.0, 32.6, 52.9, 0.131, 0.022, -0.012]),
    (22.0, [-7.3, 48.0, 77.8, 0.158, 0.038, -0.020]),
    (24.0, [-10.2, 65.6, 103.7, 0.198, 0.041, -0.028]),
    (26.0, [-13.7, 86.8, 121.1, 0.164, 0.047, -0.033]),
    (28.0, [-17.4, 108.1, 154.0, 0.194, 0.063, -0.044]),
    (30.0, [-22.1, 130.1, 185.7, 0.205, 0.053, -0.047]),
    (32.0, [-26.8, 153.9, 217.3, 0.184, 0.046, -0.052]),
    (34.0, [-32.4, 178.0, 246.1, 0.098, 0.036, -0.052]),
    (36.0, [-37.1, 199.4, 275.4, 0.026, 0.048, -0.058]),
    (38.0, [-42.3, 217.1, 312.9, -0.047, 0.096, -0.053]),
    (40.0, [-51.6, 239.9, 313.2, -0.059, 0.132, -0.050]),
    (42.0, [-20.6, 296.0, 159.6, -0.045, 0.118, -0.068]),
];
pub(crate) const FERRIS_NEW: &[(f32, [f32; 6])] = &[
    (40.0, [204.5, -418.9, -199.9, -0.468, -0.097, 0.331]),
    (42.0, [187.9, -390.4, -203.1, -0.479, -0.118, 0.323]),
    (44.0, [216.9, -334.6, -206.7, -0.497, -0.136, 0.266]),
    (46.0, [190.6, -297.2, -194.5, -0.596, -0.158, 0.239]),
    (48.0, [164.5, -255.1, -195.5, -0.719, -0.232, 0.167]),
    (50.0, [157.6, -236.4, -292.3, -0.627, -0.296, 0.088]),
    (52.0, [126.0, -214.5, -338.8, -0.474, -0.453, 0.029]),
    (54.0, [107.6, -183.6, -330.6, -0.327, -0.353, 0.088]),
    (56.0, [85.6, -148.9, -292.1, -0.228, -0.285, 0.100]),
    (58.0, [63.9, -116.3, -244.3, -0.174, -0.229, 0.087]),
    (60.0, [45.1, -86.2, -192.5, -0.126, -0.174, 0.071]),
    (62.0, [29.6, -60.1, -140.1, -0.087, -0.126, 0.053]),
    (64.0, [17.8, -38.0, -92.0, -0.055, -0.082, 0.036]),
    (66.0, [9.3, -20.7, -52.4, -0.034, -0.047, 0.020]),
    (68.0, [3.7, -8.6, -22.3, -0.016, -0.019, 0.009]),
    (70.0, [0.7, -1.7, -5.4, -0.006, -0.006, 0.002]),
    (72.0, [-0.1, 0.6, 1.8, -0.009, -0.001, 0.002]),
    (74.0, [1.1, 0.1, -0.6, -0.005, 0.006, -0.001]),
    (76.0, [0.6, 0.0, -0.5, -0.005, 0.005, -0.001]),
];

#[allow(clippy::approx_constant)] // measured keyframes (0.318 is a measured value, not 1/pi)
pub(crate) const FALL_OVER_OLD: &[(f32, [f32; 6])] = &[
    (0.0, [1.0, -0.0, 0.4, 0.002, 0.000, -0.001]),
    (2.0, [1.2, -0.0, 0.4, 0.002, 0.000, -0.001]),
    (4.0, [1.3, -0.0, 0.4, 0.002, 0.000, -0.001]),
    (6.0, [1.5, -0.0, 0.4, 0.002, 0.000, -0.001]),
    (8.0, [1.6, -0.0, 0.4, 0.002, 0.000, -0.001]),
    (10.0, [1.5, -0.0, 0.4, 0.002, 0.000, -0.001]),
    // Frames 12 to 40: the slide begins to tip at once in PowerPoint's video (the earlier rows kept it flat until frame 40, 28 frames late). The turn of row 42 is taken in by the share s that
    // the old slide's area in the picture has lost by then (the colour mask of PowerPoint's video frames 12 to 42 over frame 12's: measured, tasks/doc/reports/2026-11-29-fallover-onset.md), from row 0's pose.
    (12.0, [1.0, 0.0, 0.4, 0.002, 0.000, -0.001]),
    (14.0, [0.8, 0.2, 0.4, 0.019, 0.007, -0.002]),
    (16.0, [0.6, 0.4, 0.4, 0.038, 0.014, -0.004]),
    (18.0, [0.5, 0.6, 0.3, 0.052, 0.020, -0.005]),
    (20.0, [0.3, 0.7, 0.3, 0.064, 0.025, -0.006]),
    (22.0, [0.2, 0.9, 0.3, 0.077, 0.030, -0.007]),
    (24.0, [0.0, 1.0, 0.3, 0.090, 0.035, -0.008]),
    (26.0, [-0.2, 1.2, 0.3, 0.110, 0.043, -0.010]),
    (28.0, [-0.3, 1.3, 0.3, 0.118, 0.046, -0.010]),
    (30.0, [-0.4, 1.5, 0.3, 0.135, 0.053, -0.012]),
    (32.0, [-0.7, 1.8, 0.2, 0.159, 0.063, -0.013]),
    (34.0, [-1.0, 2.1, 0.2, 0.183, 0.073, -0.015]),
    (36.0, [-1.4, 2.5, 0.2, 0.220, 0.087, -0.018]),
    (38.0, [-1.9, 3.0, 0.1, 0.267, 0.106, -0.022]),
    (40.0, [-2.5, 3.6, 0.1, 0.322, 0.128, -0.026]),
    (42.0, [-3.1, 4.3, 0.0, 0.381, 0.152, -0.031]),
    (44.0, [-3.6, 6.7, 0.0, 0.456, 0.184, -0.051]),
    (46.0, [-5.6, 10.9, 0.0, 0.526, 0.182, -0.060]),
    (48.0, [-7.1, 15.8, 0.0, 0.606, 0.205, -0.082]),
    (50.0, [-6.8, 23.2, 0.0, 0.700, 0.213, -0.088]),
    (52.0, [-8.1, 36.9, 0.0, 0.813, 0.234, -0.127]),
    (54.0, [-11.6, 50.0, 0.2, 0.868, 0.313, -0.153]),
    (56.0, [-7.6, 72.0, 0.1, 0.977, 0.340, -0.181]),
    (58.0, [-2.2, 94.8, 0.1, 1.191, 0.305, -0.182]),
    // Frames 60 to 64: the slide is leaving through the bottom of the picture. The rows the frame-by-frame fit gave there were each a different turn of a card nearly out
    // of the picture (60: rx -0.15, rz 0.46, 108 px nearer; 62: 170 px nearer; 64: ry 1.33) and made the slide jump back into the picture for two frames (the
    // 倒れる of the comparison video, frames 47 to 49 of the transition). It goes on as it was going at frames 54 to 58 and faster (the shift down 22 px a frame, then 27, 28, 33; the turn about
    // x 0.1 a frame, then 0.13; the others as they were), and the sliver's pose is in from frame 65 so that no frame between the rows shows a turn in between. From frame 66 the rows are the fitted ones again: a sliver of the slide that PowerPoint's video keeps at the bottom.
    (60.0, [-2.2, 125.0, 0.1, 1.350, 0.305, -0.182]),
    (62.0, [-2.2, 180.0, 0.1, 1.600, 0.305, -0.182]),
    (64.0, [-2.2, 245.0, 0.1, 1.850, 0.305, -0.182]),
    (65.0, [-0.3, 389.1, 102.5, -0.004, 0.959, -1.564]),
    (66.0, [-0.3, 389.1, 102.5, -0.004, 0.959, -1.564]),
    (68.0, [-1.0, 387.5, 101.7, -0.007, 0.959, -1.582]),
    (70.0, [-0.2, 387.5, 101.7, -0.009, 0.959, -1.584]),
    (72.0, [-0.4, 387.5, 102.0, -0.007, 0.959, -1.584]),
    (74.0, [1.8, 334.7, 79.6, 0.018, 0.318, 0.034]),
    (76.0, [2.1, 334.6, 79.2, 0.018, 0.318, 0.032]),
];

pub(crate) const PAGE_CURL_SINGLE: &[(f32, f32, f32, f32)] = &[
    (14.0, 1.3, 8.5, 1.834),
    (16.0, 2.8, 13.1, 3.031),
    (18.0, 3.9, 20.0, 3.005),
    (20.0, 6.9, 39.0, 2.966),
    (22.0, 12.7, 70.4, 3.044),
    (24.0, 21.4, 134.7, 2.664),
    (26.0, 34.0, 205.0, 2.313),
    (28.0, 56.2, 214.5, 2.028),
    (30.0, 92.7, 192.1, 1.746),
    (32.0, 139.8, 182.2, 1.479),
    (34.0, 183.7, 206.4, 1.333),
    (36.0, 224.0, 263.1, 1.345),
    (38.0, 263.4, 361.5, 1.255),
    (40.0, 311.7, 515.8, 1.107),
    (42.0, 371.9, 617.3, 1.052),
    (44.0, 448.2, 571.1, 1.013),
    (46.0, 539.0, 535.8, 1.718),
    (48.0, 649.1, 700.0, 3.997),
];

/// ピールオフ's roll (`invX`, the right option; the left one is its mirror): the sheet is flat, then its curvature grows from 0 to `1 / r` over the lead `PEEL_OFF_LEAD * r` (a
/// clothoid: PowerPoint's sheet curls, its grid lines bend in front of the roll, and a circle on it is carried round without being crushed to a sliver, the frames 36 to 44; with the sheet
/// flat up to a cylinder the circle was a thin ellipse, `turn3d::roll_profile`), then it is a cylinder of radius `r`. The axis of the roll is a line at the angle `PEEL_OFF_THETA` (the direction of the side
/// that is rolled), the same throughout. The rows are (video frame, the place `c` along that direction where the sheet begins to bend, in px of a 640 px slide, the radius `r`).
/// Fitted to PowerPoint for Windows (Microsoft 365 16.0.20527, slide 41 of `audit-trans-3d-16x9-dur2000-720p-30fps.mp4`, 1280 x 720 at 30 frames a second, 2026-11-29 and 30) by running
/// ibisOffice's `transition-at` pictures against the video's frames (160 x 90, blurred with sigma 1, the mean squared difference): `c` and `r` free at each video frame 14 to 61 by a search
/// that keeps a step only when it lowers that frame's error (steps 24 and 16 px shrinking by 0.6 over 12 rounds), once for each of the lead shares 0, 0.5, 0.75, 1, 1.5 and 2.5 and the angles
/// 2.30 to 2.55 (the mean error over the frames: lead 0 and 2.38 0.00975, 0.5 0.00884, 0.75 0.00856, 1 0.00869, 1.5 0.0101; at the lead 0.75 the angle 2.30 0.0115, 2.38 0.00856, 2.46 0.00820, 2.55
/// 0.0127; at 0.6: 2.42 0.00818, 2.46 0.00831, 2.50 0.00919). The lead 0.6 and the angle 2.42 are the best of those; the error is flat from 0.5 to 0.75. The rows are those of the fit at every second frame
/// with `r` smoothed over three rows and `c` moved where the front edge of the sheet (`c` and the farthest the sheet reaches) would have gone back, so that the edge between the rolled page and the next
/// only moves on (the earlier table's edge shook over a few frames). Mean error of the table 0.0082 (0.0122 with the earlier table, the lead 0 and the angle 2.38).
pub(crate) const PEEL_OFF_THETA: f32 = 2.42;
/// The lead of the roll before its line, in radii (`roll_profile`).
pub(crate) const PEEL_OFF_LEAD: f32 = 0.6;
pub(crate) const PEEL_OFF: &[(f32, f32, f32)] = &[
    (18.0, 724.0, 400.0),
    (20.0, 527.6, 341.4),
    (22.0, 344.5, 262.5),
    (24.0, 241.8, 162.5),
    (26.0, 56.7, 79.1),
    (28.0, 58.3, 46.1),
    (30.0, 35.2, 42.0),
    (32.0, 16.6, 41.1),
    (34.0, -12.6, 43.1),
    (36.0, -41.5, 48.3),
    (38.0, -81.4, 58.2),
    (40.0, -138.9, 73.5),
    (42.0, -197.5, 93.4),
    (44.0, -278.7, 114.8),
    (46.0, -344.0, 130.9),
    (48.0, -407.2, 147.2),
    (50.0, -501.6, 181.0),
    (52.0, -567.4, 231.6),
    (54.0, -631.3, 280.8),
    (56.0, -690.7, 319.6),
    (58.0, -750.8, 340.3),
    (60.0, -804.6, 336.0),
];

/// カーテン (`curtains`, no option): the old slide's left half as a quad (frame, [inner edge at the top, inner edge at the bottom, outer edge at the
/// top, outer edge at the bottom], x in px of a 640 px slide); the right half is its mirror image. Fitted to PowerPoint for Windows
/// (Microsoft 365 16.0.20527, slide 34 of `target/fbo3d/trans3d.mp4`, 1280 x 720 at 30 frames a second) at every second video frame, 26 frames
/// from the start of the motion to the panels' leaving, each by minimising the blurred squared difference (160 x 90, sigma 1) of the picture of
/// `turn3d::curtains` to the frame (Powell's method; the pleats' shading is not in the model). Mean error per frame 0.0125 (0.0131, 0.0123,
/// 0.0106 and 0.0103 at 0.4, 0.8, 1.2 and 1.6 s; the flat stand-in at four moments 0.12). The video frame numbers are 12 + the frames since
/// the first change of the picture, as the other tables.
pub(crate) const CURTAINS: &[(f32, [f32; 4])] = &[
    (12.0, [320.0, 320.0, 0.0, 0.0]),
    (14.0, [319.4, 321.8, -0.9, 1.6]),
    (16.0, [308.6, 325.3, -6.8, 1.7]),
    (18.0, [286.8, 327.2, -9.1, -2.2]),
    (20.0, [262.4, 322.6, -7.7, -8.6]),
    (22.0, [239.2, 306.3, -6.3, -18.3]),
    (24.0, [219.3, 283.0, -8.3, -23.5]),
    (26.0, [204.1, 249.7, -40.7, -30.6]),
    (28.0, [194.2, 214.7, -98.8, -24.7]),
    (30.0, [191.0, 176.6, -103.0, -19.3]),
    (32.0, [193.8, 144.7, -159.6, -14.6]),
    (34.0, [196.1, 123.1, -151.8, -11.3]),
    (36.0, [196.9, 117.8, -149.7, -13.3]),
    (38.0, [197.2, 125.2, -151.6, -9.6]),
    (40.0, [193.8, 142.8, -97.0, -7.3]),
    (42.0, [194.2, 165.3, -101.1, 6.7]),
    (44.0, [197.0, 191.8, -100.7, 14.5]),
    (46.0, [192.8, 220.7, -96.2, 17.6]),
    (48.0, [187.3, 245.9, -30.8, 13.0]),
    (50.0, [172.0, 269.8, -24.1, 9.0]),
    (52.0, [148.1, 280.8, -34.6, 6.6]),
    (54.0, [112.8, 276.6, -54.5, -1.6]),
    (56.0, [77.1, 244.5, -116.5, -17.6]),
    (58.0, [40.3, 191.7, -131.0, -44.8]),
    (60.0, [10.2, 122.3, -51.5, -230.7]),
    (62.0, [-3.9, 41.2, -22.4, -161.8]),
];

/// 風 (`wind`; the right option, `invX`, as the other rigid tables; the left one is the mirror): the old slide's card as a rigid body, blown
/// off over the new one. Fitted to PowerPoint for Windows (Microsoft 365 16.0.20527, slide 50 of `target/fbo3d/trans3d.mp4`, the left option,
/// then mirrored) at every video frame by minimising the blurred squared difference of the model's picture (a camera of 800 px, the old card
/// over the new slide at rest) to the frame (Powell's method), 22 rows kept at every second frame until the card has left. PowerPoint's
/// slide ripples like cloth; a rigid card does not show it. Mean error per frame over the frames 0 to 42 since the start of the motion:
/// 0.0203 (0.0058, 0.0477 and 0.0252 at 0.4, 0.8 and 1.2 s; the card left in place: 0.19). The flat stand-in at four moments 0.104.
pub(crate) const WIND_OLD: &[(f32, [f32; 6])] = &[
    (12.0, [0.0, 1.1, -0.0, 0.000, 0.001, 0.000]),
    (14.0, [-2.9, 0.2, 0.5, 0.000, 0.002, 0.000]),
    (16.0, [-3.6, 0.5, 0.5, 0.000, 0.002, 0.000]),
    (18.0, [-3.1, 0.2, 0.4, 0.002, 0.002, 0.002]),
    (20.0, [-0.7, -1.9, -3.9, 0.009, 0.003, 0.003]),
    (22.0, [0.4, -3.2, -4.1, 0.009, -0.044, 0.003]),
    (24.0, [-2.7, -6.6, -3.8, 0.017, -0.069, 0.008]),
    (26.0, [-7.4, -10.0, -7.9, 0.022, -0.147, 0.008]),
    (28.0, [-16.0, -17.0, 5.2, -0.000, -0.153, 0.002]),
    (30.0, [-29.6, -20.8, 19.2, 0.034, -0.186, 0.004]),
    (32.0, [-45.8, -25.2, 22.4, 0.047, -0.186, 0.005]),
    (34.0, [-78.5, -34.2, 54.1, -0.138, -0.174, -0.037]),
    (36.0, [-105.9, -41.8, 53.5, -0.140, -0.167, -0.033]),
    (38.0, [-146.1, -51.7, 83.0, -0.324, 0.015, -0.005]),
    (40.0, [-182.4, -60.3, 107.8, -0.353, 0.184, 0.048]),
    (42.0, [-216.5, -73.3, 108.4, -0.481, 0.160, 0.091]),
    (44.0, [-258.6, -79.8, 128.5, -0.552, 0.160, 0.098]),
    (46.0, [-303.3, -87.2, 134.8, -0.620, 0.176, 0.106]),
    (48.0, [-323.3, -99.6, 139.0, -0.620, 0.171, 0.106]),
    (50.0, [-323.2, -102.2, 140.4, -0.660, 0.265, 0.105]),
    (52.0, [-293.6, -92.4, 189.4, -0.763, 0.473, 0.094]),
    (54.0, [-293.6, -103.8, 187.7, -0.771, 0.466, 0.092]),
];

/// ページめくり（両側） (`pageCurlDouble`, the left option, the file without `invX`; the other is its mirror): the leaf's shape (frame, the angle of the
/// leaf's tangent at 0, 80, 160, 240 and 320 px of its length from the hinge, in radians: 0 pointing right, pi pointing left, positive
/// lifting toward the viewer), see `turn3d::page_curl_double`. Fitted to PowerPoint for Windows (Microsoft 365 16.0.20527, slide 38 of
/// `target/fbo3d/trans3d.mp4`) at every second video frame (27 rows: Powell's method per frame from the previous frame's shape and a
/// grid of starts, a second pass with a smoothness term, and the frames whose error stood out fitted again from their neighbours'
/// mean) by minimising the blurred squared difference of the model's picture (160 x 90, sigma 1; camera 1000 px) to the frame. Mean
/// error per frame over the 52 frames of the motion 0.0047 (0.0041, 0.0072, 0.0034 and 0.0004 at 0.4, 0.8, 1.2 and 1.6 s); the table
/// of the left option on slide 39 (`invX`), mirrored: 0.0049; the flat stand-in at four moments 0.104.
#[allow(clippy::approx_constant)] // measured keyframes (3.142 is a measured value, not pi)
pub(crate) const PAGE_CURL_DOUBLE: &[(f32, [f32; 5])] = &[
    (12.0, [0.000, 0.000, 0.000, 0.000, 0.000]),
    (14.0, [-0.090, 0.054, -0.025, -0.032, 0.119]),
    (16.0, [-0.045, 0.587, -0.292, -0.139, -0.052]),
    (18.0, [0.273, 0.882, -0.325, -0.168, -0.178]),
    (20.0, [0.644, 0.977, -0.091, -0.301, -0.327]),
    (22.0, [1.044, 1.123, 0.070, -0.260, -0.330]),
    (24.0, [1.265, 0.582, 0.749, -0.621, -0.718]),
    (26.0, [1.640, 0.604, 0.983, -0.497, -0.638]),
    (28.0, [1.583, 1.258, 0.798, 0.178, -0.542]),
    (30.0, [2.151, 1.222, 0.679, 0.164, -0.473]),
    (32.0, [2.737, 1.231, 0.661, 0.187, -0.495]),
    (34.0, [3.484, 1.356, 0.678, 0.208, -0.201]),
    (36.0, [3.136, 1.884, 0.757, 0.233, 0.093]),
    (38.0, [2.781, 2.655, 0.838, 0.255, -0.054]),
    (40.0, [2.436, 3.284, 1.408, 0.295, -0.580]),
    (42.0, [2.630, 3.523, 2.257, 0.329, -0.006]),
    (44.0, [3.087, 2.693, 2.086, 1.687, -0.641]),
    (46.0, [3.281, 2.530, 2.408, 1.706, 1.309]),
    (48.0, [3.308, 2.751, 2.421, 2.108, 1.298]),
    (50.0, [3.657, 2.591, 2.651, 2.031, 4.319]),
    (52.0, [3.333, 2.825, 2.737, 2.199, 3.419]),
    (54.0, [3.022, 3.079, 2.799, 2.684, 2.959]),
    (56.0, [2.964, 3.078, 2.851, 2.722, 2.760]),
    (58.0, [2.963, 3.078, 2.855, 2.982, 2.770]),
    (60.0, [3.123, 3.061, 3.120, 2.935, 3.211]),
    (62.0, [3.249, 3.077, 3.220, 2.941, 3.219]),
    (64.0, [3.033, 3.142, 3.163, 3.134, 3.144]),
];

/// ドレープ (`drape`; the right option, `invX`; the left one is the mirror): the new slide's card falls onto the old one, then settles with a
/// wobble. Fitted to PowerPoint for Windows (Microsoft 365 16.0.20527, slide 52 of `target/fbo3d/trans3d.mp4`, the left option, mirrored) by
/// minimising the blurred squared difference of the model's picture (a camera of 800 px; the old slide at rest under the card) to the frame.
/// From frame 14 to 40 (the settling) every second video frame, one pose each, fitted from the previous: mean error 0.0018 (the new card
/// left at rest: 0.0137). The first 12 video frames (the fall, about 0.4 s) are NOT fitted well: the rows are a smoothed choice among poses
/// from a grid search whose errors were 0.02 to 0.055 (the old slide alone: 0.04 to 0.30); PowerPoint's card bends and flips as it falls,
/// and the rigid card with the old slide behind does not show it. The flat stand-in at four moments 0.295.
pub(crate) const DRAPE_NEW: &[(f32, [f32; 6])] = &[
    (14.0, [-2.6, -250.0, 100.0, 0.770, 0.000, 0.000]),
    (18.0, [-1.3, -195.0, 101.0, 0.800, -0.060, 0.000]),
    (20.0, [-8.0, -190.0, 101.0, 0.300, 0.000, -0.040]),
    (22.0, [-1.0, -49.0, 100.0, -0.500, 0.100, 0.000]),
    (24.0, [-1.9, -1.5, 100.0, -0.800, 0.000, 0.000]),
    (26.0, [-1.1, 0.2, 10.3, 0.096, 0.031, -0.003]),
    (28.0, [-1.4, 1.3, 10.9, 0.115, 0.020, -0.007]),
    (30.0, [-1.3, -1.0, -9.6, -0.042, 0.059, -0.003]),
    (32.0, [-1.9, -2.0, -29.2, -0.110, 0.071, 0.000]),
    (34.0, [-1.9, -3.1, -35.1, -0.156, 0.074, 0.000]),
    (36.0, [-1.2, -2.8, -38.3, -0.178, 0.080, 0.004]),
    (38.0, [-1.1, -2.8, -36.3, -0.188, 0.069, 0.005]),
    (40.0, [-0.8, -2.3, -29.2, -0.181, 0.066, 0.004]),
    (42.0, [-0.8, -1.3, -24.6, -0.162, 0.058, 0.004]),
    (44.0, [-0.8, -0.8, -18.2, -0.137, 0.035, 0.003]),
    (46.0, [-1.1, -0.7, -13.0, -0.088, 0.029, 0.003]),
    (48.0, [-0.8, -0.5, -10.6, -0.071, 0.028, 0.003]),
    (50.0, [-0.6, -0.8, -3.6, -0.028, 0.025, 0.000]),
    (52.0, [-0.2, -0.1, -1.0, -0.018, 0.023, 0.000]),
    (56.0, [0.0, 0.0, 0.0, 0.000, 0.000, 0.000]),
    (80.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];

/// 紙飛行機 (`airplane`): the rows are (video frame, [shift x, y, z of the folded plane (px of a 640 px slide), its turns about x, y, z (radians; applied
/// in the order y, x, z, as above), the fold angle of the plane's two halves about the vertical middle line, the sideways shift of the two wings
/// (px; they slide out to the left and the right, flat, and leave the picture at 317 px)]). Fitted per video frame (the non-`invX` file, the
/// 4-colour slides, 1280 x 720 at 30 frames a second, `scripts/transition-fit/airplane.py`: the blurred squared difference of the
/// model's picture to the frame, Powell's method from the previous frame's values; the mean over the 54 frames of the motion 0.0080
/// (0.0003 to 0.0134), the flat stand-in 0.168; the picture's shade of the faces, `1 - 0.4 (1 - |n_z|)`, 0.0096 over frames 3524 to 3562
/// against 0.0102 and 0.0098 for 0.2 and 0.5). Every second frame is kept.
pub(crate) const AIRPLANE: &[(f32, [f32; 8])] = &[
    (12.0, [0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000]),
    (14.0, [0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 0.000, 3.624]),
    (16.0, [0.000, 0.000, -4.693, 0.000, 0.000, 0.000, 0.000, 37.939]),
    (18.0, [0.000, 0.000, -4.693, 0.000, 0.000, 0.000, 0.000, 70.088]),
    (20.0, [-2.804, 1.464, -2.314, 0.085, -0.137, 0.046, 0.290, 110.093]),
    (22.0, [-6.860, 4.794, -2.808, 0.073, -0.172, 0.089, 0.282, 155.168]),
    (24.0, [-9.615, 9.122, -14.572, 0.157, -0.253, 0.153, 0.362, 200.148]),
    (26.0, [-16.143, 14.791, -26.869, 0.214, -0.312, 0.230, 0.336, 243.738]),
    (28.0, [-23.729, 22.049, -30.037, 0.290, -0.395, 0.336, 0.313, 281.326]),
    (30.0, [-30.714, 27.495, -33.639, 0.307, -0.494, 0.440, 0.359, 317.124]),
    (32.0, [-39.554, 32.475, -28.633, 0.303, -0.542, 0.505, 0.365, 700.000]),
    (34.0, [-45.930, 43.286, -34.079, 0.349, -0.649, 0.626, 0.483, 700.000]),
    (36.0, [-54.505, 50.239, -33.045, 0.377, -0.728, 0.704, 0.562, 700.000]),
    (38.0, [-63.257, 57.528, -31.554, 0.347, -0.775, 0.752, 0.551, 700.000]),
    (40.0, [-68.911, 60.943, -17.504, 0.355, -0.833, 0.780, 0.578, 700.000]),
    (42.0, [-69.909, 62.025, -3.533, 0.378, -0.874, 0.780, 0.635, 700.000]),
    (44.0, [-84.208, 67.892, 1.433, 0.395, -0.910, 0.836, 0.551, 700.000]),
    (46.0, [-94.247, 72.061, 3.102, 0.384, -0.954, 0.882, 0.508, 700.000]),
    (48.0, [-102.693, 73.982, 1.203, 0.427, -0.983, 0.904, 0.472, 700.000]),
    (50.0, [-107.111, 75.011, 3.625, 0.429, -0.991, 0.904, 0.477, 700.000]),
    (52.0, [-111.631, 78.032, 2.939, 0.511, -1.021, 0.922, 0.550, 700.000]),
    (54.0, [-113.238, 79.028, 3.446, 0.524, -1.023, 0.922, 0.548, 700.000]),
    (56.0, [-115.186, 79.409, 6.985, 0.544, -1.026, 0.923, 0.548, 700.000]),
    (58.0, [-115.186, 79.409, 6.984, 0.544, -1.026, 0.923, 0.548, 700.000]),
    (60.0, [-115.279, 79.436, 8.437, 0.550, -1.028, 0.925, 0.545, 700.000]),
    (62.0, [-102.216, 57.115, -50.165, 0.420, -0.947, 0.949, 0.375, 700.000]),
    (64.0, [14.946, -51.561, -251.038, 0.447, -0.915, 0.946, 0.320, 700.000]),
    (65.0, [108.302, -124.337, -422.634, 0.605, -0.836, 0.903, 0.540, 700.000]),
];

/// A face of the paper crane that 折り紙 (`origami`) folds the old slide into: its outline at the crane's rest (x, y in px of a 640 x 360 slide), the
/// triangles of the outline (by the outline's corner numbers), and for a face that shows the slide (`color` 0 to 3: the red, green, blue and
/// yellow quarters of the test slides, that is the top left, top right, bottom left and bottom right of the slide) the part of the slide it is
/// made of (`rect`: u0, v0, u1, v1 of the slide, the corners of the outline mapped to it by its bounding box); `color` 4 is paper's white back.
pub(crate) struct CraneFace {
    pub color: u8,
    pub rect: [f32; 4],
    pub poly: &'static [[f32; 2]],
    pub(crate) tris: &'static [[u8; 3]],
}

/// The crane of 折り紙 and the poses that fold the slide into it and make it fly off. The faces were read from the colours of PowerPoint for
/// Windows' video of the effect (Microsoft 365 16.0.20527, `trans3d.mp4`, the file without `invX`, frame 3700 of the 30 frames a second, 1280 x 720,
/// the pixels that differ from the new slide, one face for each connected colour region, the outline simplified to a polygon with at most 16
/// corners: `scripts/transition-fit/crane.py`). The rows of `ORIGAMI_POSE` are (frame, [`lam`, scale, turn, shift x, shift y, shear, stretch]):
/// `lam` is how far the folding went (the corners of each face on the slide, 0, and at the crane, 1: a straight line between), and the rest is
/// the affine map of the whole crane about the middle of the slide (the 2 x 2 matrix is scale x turn x [[1, shear], [0, stretch]]), found for
/// each video frame by Powell's method on the blurred squared difference of the picture to the frame (160 x 90, sigma 1), from the plateau at 3700
/// outwards. The frames from 3716 on (the crane flies off to the upper right and leaves through the corner; scale, turn, shear and stretch kept as at 3715 and only the scale, shift x and shift y fitted, as with all of them free the fit shrank the crane to hide in the cut at the picture's edge) run to 3742 (the rows of 3729 to 3735 are the straight line from 3728 to 3736: the crane is cut by the picture's edge there, the fit jumped from 277 to 450 px in one frame and the crane left the picture in one frame). The mean squared difference over the 47 frames of 3690 to 3736 was 0.0206 with every number free (a rigid card 0.030, the flat stand-in 0.177, the new slide
/// alone 0.065); 0.008 on the plateau, up to 0.05 in the first frames of the folding (the folding is not a straight line from the slide to
/// the crane in PowerPoint) and 0.03 while the crane turns toward the viewer. The slide is flat before the first row.
pub(crate) const CRANE: &[CraneFace] = &[
    CraneFace { color: 0, rect: [0.0000, 0.0000, 0.5000, 0.5000], poly: &[[279.0, 74.0], [309.0, 84.0], [378.5, 134.0], [278.0, 148.5]], tris: &[[3, 0, 1], [1, 2, 3]] },
    CraneFace { color: 1, rect: [0.5000, 0.0000, 0.9199, 0.5000], poly: &[[537.5, 120.0], [455.5, 202.5], [411.0, 173.5], [385.0, 148.5], [382.0, 137.5], [526.0, 118.0]], tris: &[[5, 0, 1], [5, 1, 2], [5, 2, 3], [3, 4, 5]] },
    CraneFace { color: 1, rect: [0.9199, 0.0000, 1.0000, 0.5000], poly: &[[486.5, 127.0], [452.5, 158.5], [438.0, 149.5]], tris: &[[0, 1, 2]] },
    CraneFace { color: 2, rect: [0.0000, 0.5000, 0.5000, 1.0000], poly: &[[331.5, 277.5], [308.0, 279.0], [196.5, 256.5], [134.0, 230.0], [292.5, 142.0], [320.5, 164.0]], tris: &[[5, 0, 1], [5, 1, 2], [5, 2, 3], [3, 4, 5]] },
    CraneFace { color: 3, rect: [0.5000, 0.5000, 0.8614, 1.0000], poly: &[[325.0, 171.5], [351.5, 167.5], [378.5, 195.0], [372.5, 294.5], [301.0, 263.5]], tris: &[[4, 0, 1], [4, 1, 2], [2, 3, 4]] },
    CraneFace { color: 3, rect: [0.8614, 0.5000, 1.0000, 1.0000], poly: &[[456.5, 175.0], [439.5, 215.5], [395.0, 232.5], [393.0, 195.0], [406.0, 181.0]], tris: &[[4, 0, 1], [4, 1, 2], [2, 3, 4]] },
    CraneFace { color: 4, rect: [0.0000, 0.0000, 0.0000, 0.0000], poly: &[[280.0, 45.0], [280.0, 73.5], [311.5, 84.5], [379.5, 135.0], [453.0, 171.5], [469.5, 170.5], [526.0, 117.5], [530.5, 117.5], [514.0, 114.0], [491.5, 124.0], [451.0, 159.0]], tris: &[[10, 9, 8], [8, 7, 6], [10, 8, 6], [10, 6, 5], [10, 5, 4], [0, 10, 4], [0, 4, 3], [0, 3, 2], [2, 1, 0]] },
    CraneFace { color: 4, rect: [0.0000, 0.0000, 0.0000, 0.0000], poly: &[[416.5, 178.0], [384.5, 148.5], [378.0, 156.5], [353.0, 167.5], [379.0, 194.0], [362.0, 210.0], [372.5, 295.0], [332.5, 277.0], [308.0, 280.0], [194.5, 257.0], [134.0, 231.5], [110.0, 244.5], [397.5, 303.5], [392.5, 193.0], [400.5, 189.5], [405.0, 180.5]], tris: &[[15, 14, 13], [11, 10, 9], [12, 11, 9], [12, 9, 8], [8, 7, 6], [12, 8, 6], [13, 12, 6], [13, 6, 5], [15, 13, 5], [15, 5, 4], [15, 4, 3], [0, 15, 3], [0, 3, 2], [2, 1, 0]] },
    CraneFace { color: 4, rect: [0.0000, 0.0000, 0.0000, 0.0000], poly: &[[464.5, 174.0], [457.0, 175.0], [442.0, 214.5], [424.0, 222.5], [444.5, 216.5], [453.5, 206.5]], tris: &[[0, 5, 4], [4, 3, 2], [0, 4, 2], [2, 1, 0]] },
];

pub(crate) const ORIGAMI_POSE: &[(f32, [f32; 7])] = &[
    (14.0, [0.3818, 0.8998, -0.0023, -4.9435, 0.6417, 0.1162, 1.3673]),
    (15.0, [0.5443, 0.8938, -0.0655, -6.0026, 0.6790, 0.0525, 1.3864]),
    (16.0, [0.6910, 0.9027, -0.0681, 0.8181, 0.5869, 0.0529, 1.3866]),
    (17.0, [0.8324, 0.9799, -0.0842, 5.1652, 0.1803, 0.0638, 1.2015]),
    (18.0, [0.9635, 1.0056, -0.0802, 1.5794, -0.4336, 0.0641, 1.0796]),
    (19.0, [0.9907, 1.0209, -0.0050, 0.0605, -4.0488, -0.0012, 0.9966]),
    (20.0, [1.0008, 1.0029, 0.0031, -0.1544, -1.3093, -0.0008, 0.9950]),
    (21.0, [1.0008, 1.0029, 0.0031, -0.1544, -1.3093, -0.0008, 0.9950]),
    (22.0, [1.0009, 1.0029, 0.0033, -0.1759, -1.3027, -0.0006, 0.9951]),
    (23.0, [1.0009, 1.0029, 0.0030, -0.1734, -1.2954, -0.0006, 0.9951]),
    (24.0, [1.0008, 1.0031, 0.0030, -0.1516, 0.0107, 0.0004, 1.0000]),
    (25.0, [1.0014, 1.0031, 0.0031, -0.1664, 3.6277, -0.0001, 1.0009]),
    (26.0, [1.0014, 1.0030, 0.0031, -0.1796, 6.2554, -0.0001, 1.0010]),
    (27.0, [0.9994, 0.9995, 0.0070, -0.5473, 9.0285, -0.0151, 1.0216]),
    (28.0, [1.0003, 0.9995, 0.0086, -0.6476, 13.3279, -0.0107, 1.0260]),
    (29.0, [1.0008, 0.9862, 0.0558, -8.9176, 13.3904, 0.0346, 1.0140]),
    (30.0, [1.0002, 1.0038, 0.0601, -8.9282, 15.3618, 0.0337, 1.0139]),
    (31.0, [0.9775, 1.0036, 0.0682, -12.1266, 18.3101, 0.0370, 1.0223]),
    (32.0, [0.9708, 1.0239, 0.0252, -9.8382, 25.1223, 0.0088, 1.0231]),
    (33.0, [0.9708, 0.9905, 0.1332, -14.4075, 26.7403, 0.0699, 1.0231]),
    (34.0, [0.9779, 0.9799, 0.0145, -4.6438, 31.0934, -0.0181, 1.0968]),
    (35.0, [1.0119, 0.9513, 0.1741, -5.7288, 29.4735, 0.0887, 1.1221]),
    (36.0, [0.8543, 0.8857, 0.0389, 7.8416, 32.4148, -0.0724, 1.0950]),
    (37.0, [1.0155, 0.9165, 0.1343, 4.3885, 32.9962, 0.1486, 1.1523]),
    (38.0, [1.0166, 0.9212, 0.0615, 15.0463, 36.1640, 0.1497, 1.1514]),
    (39.0, [1.0160, 0.8652, 0.1209, 20.5186, 36.6379, 0.2492, 1.1764]),
    (40.0, [1.0000, 0.8551, 0.1209, 35.9341, 39.1300, 0.2492, 1.1764]),
    (41.0, [1.0000, 0.8322, 0.1209, 51.9327, 38.3926, 0.2492, 1.1764]),
    (42.0, [1.0000, 0.8169, 0.1209, 65.4407, 30.3944, 0.2492, 1.1764]),
    (43.0, [1.0000, 0.8017, 0.1209, 90.0657, 32.1905, 0.2492, 1.1764]),
    (44.0, [1.0000, 0.8050, 0.1209, 115.0672, 17.1856, 0.2492, 1.1764]),
    (45.0, [1.0000, 0.8017, 0.1209, 133.5861, 20.7801, 0.2492, 1.1764]),
    (46.0, [1.0000, 0.8004, 0.1209, 159.7899, 5.7215, 0.2492, 1.1764]),
    (47.0, [1.0000, 0.8008, 0.1209, 173.4207, 0.9780, 0.2492, 1.1764]),
    (48.0, [1.0000, 0.8001, 0.1209, 195.9629, -18.2462, 0.2492, 1.1764]),
    (49.0, [1.0000, 0.8027, 0.1209, 216.8880, -25.3710, 0.2492, 1.1764]),
    (50.0, [1.0000, 0.8009, 0.1209, 240.7831, -40.4642, 0.2492, 1.1764]),
    (51.0, [1.0000, 0.8001, 0.1209, 252.1253, -54.0981, 0.2492, 1.1764]),
    (52.0, [1.0000, 0.8005, 0.1209, 277.1409, -69.1138, 0.2492, 1.1764]),
    (53.0, [1.0000, 0.8254, 0.1209, 304.9001, -78.1641, 0.2492, 1.1764]),
    (54.0, [1.0000, 0.8504, 0.1209, 332.6593, -87.2143, 0.2492, 1.1764]),
    (55.0, [1.0000, 0.8855, 0.1503, 357.4570, -102.1964, 0.2286, 1.2170]),
    (56.0, [1.0000, 0.8864, 0.1532, 369.2970, -104.6415, 0.2564, 1.1595]),
    (57.0, [1.0000, 0.8987, 0.1694, 379.4115, -111.9370, 0.2818, 1.2631]),
    (58.0, [1.0000, 0.8997, 0.1857, 393.4865, -129.2795, 0.2789, 1.2610]),
    (59.0, [1.0000, 0.9095, 0.2671, 403.9646, -142.3074, 0.2511, 1.2759]),
    (60.0, [1.0000, 0.8648, 0.3209, 413.8403, -145.1920, 0.2971, 1.3565]),
    (61.0, [1.0000, 0.8654, 0.3307, 417.1996, -157.6445, 0.2920, 1.3582]),
    (62.0, [1.0000, 0.8647, 0.2481, 427.1670, -153.7917, 0.2441, 1.3630]),
    (63.0, [1.0000, 0.8548, 0.1911, 434.9814, -182.8187, 0.2926, 1.3972]),
    (64.0, [1.0000, 0.8556, 0.2195, 459.4038, -176.7761, 0.2587, 1.3348]),
    (65.0, [1.0000, 0.9099, 0.2146, 494.0883, -169.9633, 0.1843, 1.4395]),
    (66.0, [1.0000, 0.8958, 0.1326, 487.4543, -198.8196, 0.1831, 1.3416]),
    // The crane's last pixels leave through the corner (K0071, `w3_origami.mp4`, PowerPoint for Windows 16.0.20625, 1280 x 720, 1000/33 frames a second): PowerPoint's last non-blue pixels are
    // 49 at frame 66 (the picture's x 312 to 319 of 320, y 11 to 21 of 180), 6 at 67 (x 318 to 319, y 23 to 25) and none at 68, the time of a transition mapped to the frame as everywhere here
    // (the first change of the picture at 14); the table ended at 66, where 44 pixels were still to leave. Row 67: scale, shift x and shift y fitted (area and extent of the part still on
    // the picture against PowerPoint's: 4 pixels at x 318, y 24, against 6 at x 318 to 319, y 23 to 25); row 68: the same pose moved on until none of the crane is on the picture.
    (67.0, [1.0000, 0.9854, 0.1209, 512.8300, -182.9700, 0.2492, 1.1764]),
    (68.0, [1.0000, 0.9854, 0.1209, 525.0000, -186.0000, 0.2492, 1.1764]),
    // Frames 55 to 68 refitted on the crane's tail (K0071, `w3_origami.mp4`, PowerPoint for Windows 16.0.20625, 1280 x 720 at 1000/33 frames a second; the 2 s transition of slide 6, the first
    // change of the picture at row 14, a frame of the video 1 / 30 s after it): the earlier rows of the tail (from `trans3d.mp4`) left too little of the crane on the picture, 365 pixels at 60
    // where PowerPoint's has 1390 (of 320 x 180, a pixel that is not the new slide's blue), 343 against 859 at 62, and ended at 66 with 44 pixels to go (PowerPoint's last pixels: 49 at 66, 6 at
    // 67, none at 68). Each row's scale, turn, shift x, shift y, shear and stretch were fitted by Nelder-Mead on the area and the extent (left, top, right, bottom) of the part of the crane (the faces
    // of `CRANE` placed as `origami` places them) that is on the picture, against the video's: the area to a fifth of its edge pixels, the extent to a cell, turn, shear and stretch kept near the row
    // before. The fit's error: the areas at frames 55 to 67 are 2472, 1960, 1880, 1500, 1384, 1012, 940, 692, 476, 160, 48, 44, 8 against PowerPoint's divided by 1.25: 2911, 2040, 2175, 1522, 1474,
    // 1112, 942, 687, 466, 155, 58, 39, 5 (a quarter short at the worst, frame 57); the extents are within 2 cells but 6 (the left edge at 57, the top at 57 and 59). Row 68: row 67's pose moved on
    // until none of the crane is on the picture.
    (67.0, [1.0000, 0.8883, 0.0996, 494.4825, -192.3378, 0.1932, 1.3754]),
    (68.0, [1.0000, 0.8883, 0.0996, 525.0000, -200.0000, 0.1932, 1.3754]),
];

