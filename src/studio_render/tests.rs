use super::*;

#[test]
fn test_studio_timelapse_history_replay_and_poster() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    crate::gpu::init_gpu(&assets, true);
    let tmp = std::env::temp_dir().join("ouranix_test_v011_studio");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // Build a miniature 3-step pavilion with water moat & lantern so undo_stack has 3 real steps!
    let mut w = World::new(&assets);
    w.name = "StudioPavilion".to_string();
    let stone = w.palette.get_or_insert("stone_bricks");
    let oak = w.palette.get_or_insert("oak_planks");
    let water = w.palette.get_or_insert("water");
    let lantern = w.palette.get_or_insert("lantern");

    // Step 1: Foundation & water reflection pool
    w.begin_tx("地基与水池", false);
    for x in -6..=6 {
        for z in -6..=6 {
            w.set_id(x, 63, z, if z > 1 { water } else { stone });
        }
    }
    w.commit_tx();

    // Step 2: Pillars
    w.begin_tx("立柱结构", false);
    for &(px, pz) in &[(-4, -4), (4, -4), (-4, 0), (4, 0)] {
        for y in 64..=69 {
            w.set_id(px, y, pz, stone);
        }
    }
    w.commit_tx();

    // Step 3: Roof & warm lantern
    w.begin_tx("屋顶与灯笼", false);
    for x in -5..=5 {
        for z in -5..=1 {
            w.set_id(x, 70, z, oak);
        }
    }
    w.set_id(0, 69, -2, lantern);
    w.commit_tx();

    assert_eq!(w.undo_stack.len(), 3);

    // 1. Cinematic Poster test (640x360, 2x SSAA)
    let req_p = StudioRenderRequest {
        mode: "poster".into(),
        quality: "cinematic".into(),
        width: Some(640),
        height: Some(360),
        ssaa: Some(2),
        time_of_day: "sunset".into(),
        ..Default::default()
    };
    let res_p = execute_studio_render(w.clone_for_studio(false), &tmp, &req_p, "test-poster", None)
        .unwrap();
    assert_eq!(res_p.status, "done");
    assert!(Path::new(&res_p.path).is_file());

    // 2. Build-Growth Timelapse test using real TxRecord history (2 seconds @ 15fps = 30 frames)
    let req_tl = StudioRenderRequest {
        mode: "timelapse".into(),
        quality: "cinematic".into(),
        width: Some(640),
        height: Some(360),
        fps: Some(15),
        duration_sec: Some(2.0),
        ssaa: Some(1),
        time_of_day: "sweep".into(),
        timelapse_strategy: "auto".into(),
        ..Default::default()
    };
    let res_tl =
        execute_studio_render(w.clone_for_studio(true), &tmp, &req_tl, "test-tl", None).unwrap();
    assert_eq!(res_tl.status, "done");
    assert_eq!(res_tl.timelapse_strategy, "history");
    assert_eq!(res_tl.history_steps, 3);
    assert!(Path::new(&res_tl.path).is_file());
    assert!(fs::metadata(&res_tl.path).unwrap().len() > 2048);

    // Live world must remain 100% untouched!
    assert_eq!(w.undo_stack.len(), 3);
    assert_eq!(w.get_id(0, 69, -2), lantern);

    // Optional visual inspection export when OURANIX_VERIFY_STUDIO_DIR is set
    if let Ok(vdir_s) = std::env::var("OURANIX_VERIFY_STUDIO_DIR") {
        let vdir = PathBuf::from(vdir_s);
        let _ = fs::create_dir_all(&vdir);
        let mut scene = World::new(&assets);
        scene.name = "LakesidePavilion".to_string();
        let sb = scene.palette.get_or_insert("stone_bricks");
        let pd = scene.palette.get_or_insert("polished_deepslate");
        let dt = scene
            .palette
            .get_or_insert("deepslate_tile_stairs[facing=north,half=bottom]");
        let dt_s = scene
            .palette
            .get_or_insert("deepslate_tile_stairs[facing=south,half=bottom]");
        let oak = scene.palette.get_or_insert("oak_planks");
        let sp = scene.palette.get_or_insert("spruce_log[axis=y]");
        let water = scene.palette.get_or_insert("water");
        let grass = scene.palette.get_or_insert("grass_block");
        let sand = scene.palette.get_or_insert("sand");
        let leaves = scene.palette.get_or_insert("oak_leaves[persistent=true]");
        let lant = scene.palette.get_or_insert("lantern[hanging=true]");
        let glow = scene.palette.get_or_insert("ochre_froglight");
        let glass = scene.palette.get_or_insert("glass_pane");

        // Step 1: Lakeside terrain & canal water
        scene.begin_tx("地形与镜面运河", false);
        for x in -18..=18 {
            for z in -16..=18 {
                if z > 4 {
                    scene.set_id(x, 60, z, sand);
                    scene.set_id(x, 61, z, water);
                    scene.set_id(x, 62, z, water);
                    scene.set_id(x, 63, z, water);
                } else {
                    scene.set_id(x, 62, z, sb);
                    scene.set_id(x, 63, z, if x.abs() <= 10 && z >= -10 { sb } else { grass });
                }
            }
        }
        scene.commit_tx();

        // Step 2: Colonnade pillars & Gothic arches (for Tyndall sunbeams!)
        scene.begin_tx("石柱与连拱廊", false);
        for &(px, pz) in &[
            (-8, -8),
            (-4, -8),
            (0, -8),
            (4, -8),
            (8, -8),
            (-8, 2),
            (-4, 2),
            (4, 2),
            (8, 2),
            (-8, -3),
            (8, -3),
        ] {
            for y in 64..=72 {
                scene.set_id(px, y, pz, if y == 64 || y == 72 { pd } else { sb });
            }
        }
        // Side walls with arched openings & warm interior floor
        for x in -7..=7 {
            for z in -7..=1 {
                scene.set_id(x, 64, z, oak);
            }
        }
        for x in -8..=8 {
            scene.set_id(x, 73, 2, pd);
            scene.set_id(x, 73, -8, pd);
            if x.abs() == 2 || x.abs() == 6 {
                scene.set_id(x, 72, 2, sb);
                scene.set_id(x, 72, -8, sb);
            }
        }
        for z in -8..=2 {
            scene.set_id(-8, 73, z, pd);
            scene.set_id(8, 73, z, pd);
            if z == -5 || z == -1 {
                for y in 65..=70 {
                    scene.set_id(-8, y, z, glass);
                    scene.set_id(8, y, z, glass);
                }
            }
        }
        scene.commit_tx();

        // Step 3: Pitched dark deepslate roof + spire + courtyard oak trees
        scene.begin_tx("深板岩坡顶与林荫", false);
        for step in 0..=6 {
            let y = 74 + step;
            let z_f = 3 - step;
            let z_b = -9 + step;
            for x in -9..=9 {
                if z_f >= z_b {
                    scene.set_id(x, y, z_f, dt);
                    scene.set_id(x, y, z_b, dt_s);
                    if step > 0 {
                        for zi in (z_b + 1)..z_f {
                            if x.abs() == 8 {
                                scene.set_id(x, y, zi, oak);
                            }
                        }
                    }
                }
            }
        }
        // Two flanking trees for dappled soft shadows!
        for &(tx, tz) in &[(-14, 0), (14, -1)] {
            for y in 64..=70 {
                scene.set_id(tx, y, tz, sp);
            }
            for dy in 0..=3 {
                let r = 3 - dy / 2;
                for dx in -r..=r {
                    for dz in -r..=r {
                        if dx * dx + dz * dz <= r * r + 1 {
                            scene.set_id(tx + dx, 69 + dy, tz + dz, leaves);
                        }
                    }
                }
            }
        }
        scene.commit_tx();

        // Step 4: Warm lanterns & glowing hearth (for GI & water reflections!)
        scene.begin_tx("暖光灯笼与氛围照明", false);
        for &(lx, ly, lz) in &[
            (-4, 71, 2),
            (4, 71, 2),
            (0, 72, -3),
            (-4, 68, -4),
            (4, 68, -4),
        ] {
            scene.set_id(lx, ly, lz, lant);
        }
        scene.set_id(0, 65, -3, glow);
        scene.set_id(-6, 65, 3, lant);
        scene.set_id(6, 65, 3, lant);
        scene.commit_tx();

        let cam_hero = [18.0, 72.5, 22.0];
        let look_hero = [0.0, 69.5, -2.0];
        // A) Standard Sunset (before)
        let std_png = crate::raycast::render_camera_png(
            &scene,
            &crate::raycast::CameraView::new(
                cam_hero,
                look_hero,
                48.0,
                [1280, 720],
                400.0,
                "sunset",
                None,
            ),
        );
        fs::write(vdir.join("01_standard_sunset.png"), &std_png).unwrap();
        // B) Cinematic Sunset (2x SSAA, volumetric god rays, soft shadows, water reflections, warm GI)
        let cin_cfg = RenderSettings::cinematic();
        let cin_sun = crate::raycast::render_camera_png_ex(
            &scene,
            &crate::raycast::CameraView::new(
                cam_hero,
                look_hero,
                48.0,
                [1280, 720],
                400.0,
                "sunset",
                None,
            ),
            &cin_cfg,
            None,
        );
        fs::write(vdir.join("02_cinematic_sunset.png"), &cin_sun).unwrap();
        // C) Cinematic Bright Day
        let cin_day = crate::raycast::render_camera_png_ex(
            &scene,
            &crate::raycast::CameraView::new(
                cam_hero,
                look_hero,
                48.0,
                [1280, 720],
                400.0,
                "day",
                None,
            ),
            &cin_cfg,
            None,
        );
        fs::write(vdir.join("03_cinematic_day.png"), &cin_day).unwrap();
        // D) Cinematic Warm Lantern Night (with True Pre-ACES HDR Bloom!)
        let cin_night = crate::raycast::render_camera_png_ex(
            &scene,
            &crate::raycast::CameraView::new(
                cam_hero,
                look_hero,
                48.0,
                [1280, 720],
                400.0,
                "night",
                None,
            ),
            &cin_cfg,
            None,
        );
        fs::write(vdir.join("04_cinematic_night.png"), &cin_night).unwrap();
        // E) Backlit Tyndall God Rays shot looking across the canal & colonnade toward the low golden sun!
        let mut gr_cfg = RenderSettings::cinematic();
        gr_cfg.fog_density = 1.45;
        let cin_godrays = crate::raycast::render_camera_png_ex(
            &scene,
            &crate::raycast::CameraView::new(
                [-14.0, 67.2, -12.0],
                [3.0, 69.5, 4.0],
                54.0,
                [1280, 720],
                400.0,
                "sunset",
                None,
            ),
            &gr_cfg,
            None,
        );
        fs::write(vdir.join("06_cinematic_godrays.png"), &cin_godrays).unwrap();
        // F) Pro Max Night HDR Bloom (0.85) + Cinema Corner Watermark Pill!
        let wm_req = StudioRenderRequest {
            mode: "poster".into(),
            quality: "cinematic".into(),
            width: Some(1280),
            height: Some(720),
            ssaa: Some(2),
            time_of_day: "night".into(),
            cam: Some(cam_hero),
            look_at: Some(look_hero),
            bloom_strength: 0.85,
            watermark: true,
            name: Some("Lantern_Courtyard".into()),
            ..Default::default()
        };
        let wm_res = execute_studio_render(
            scene.clone_for_studio(false),
            &vdir,
            &wm_req,
            "verify-wm",
            None,
        )
        .unwrap();
        let _ = fs::copy(
            &wm_res.path,
            vdir.join("07_promax_hdr_bloom_night_watermark.png"),
        );

        // G) Pro Max Physical Thin-Lens Bokeh DOF (aperture=0.42 focused on pavilion!) + Watermark
        let dof_req = StudioRenderRequest {
            mode: "poster".into(),
            quality: "cinematic".into(),
            width: Some(1280),
            height: Some(720),
            ssaa: Some(2),
            time_of_day: "sunset".into(),
            cam: Some([11.5, 67.8, 12.5]),
            look_at: Some([0.0, 68.5, -2.0]),
            dof_aperture: 0.42,
            bloom_strength: 0.52,
            watermark: true,
            watermark_text: Some("OURANIX PRO | BOKEH DOF + HDR BLOOM · MC 26.3".into()),
            name: Some("Pavilion_Bokeh".into()),
            ..Default::default()
        };
        let dof_res = execute_studio_render(
            scene.clone_for_studio(false),
            &vdir,
            &dof_req,
            "verify-dof",
            None,
        )
        .unwrap();
        let _ = fs::copy(&dof_res.path, vdir.join("08_promax_bokeh_dof_sunset.png"));

        // H) Pro Max Catmull-Rom 4-Keyframe Fly-Through MP4 (3s @ 60fps = 180 frames)!
        let kf_req = StudioRenderRequest {
            mode: "keyframe".into(),
            quality: "cinematic".into(),
            width: Some(1280),
            height: Some(720),
            fps: Some(60),
            duration_sec: Some(3.0),
            ssaa: Some(1),
            time_of_day: "sunset".into(),
            bloom_strength: 0.55,
            watermark: true,
            keyframes: vec![
                StudioKeyframe {
                    cam: [18.0, 72.0, 22.0],
                    look_at: [0.0, 68.5, -2.0],
                    fov_deg: Some(48.0),
                },
                StudioKeyframe {
                    cam: [7.0, 68.0, 12.0],
                    look_at: [0.0, 68.2, -2.0],
                    fov_deg: Some(54.0),
                },
                StudioKeyframe {
                    cam: [-9.0, 68.5, 7.0],
                    look_at: [0.0, 69.0, -3.0],
                    fov_deg: Some(52.0),
                },
                StudioKeyframe {
                    cam: [-16.0, 76.0, -14.0],
                    look_at: [0.0, 68.0, 0.0],
                    fov_deg: Some(46.0),
                },
            ],
            name: Some("Pavilion_Keyframe".into()),
            ..Default::default()
        };
        let kf_res = execute_studio_render(
            scene.clone_for_studio(false),
            &vdir,
            &kf_req,
            "verify-kf",
            None,
        )
        .unwrap();
        eprintln!("VERIFY STUDIO KEYFRAME MP4: {:?}", kf_res);

        // I) Dynamic Weather 1: Rainy Night (sky-exposed wet stone puddle reflections + rain streaks + warm lantern bloom)
        let rain_req = StudioRenderRequest {
            mode: "poster".into(),
            quality: "cinematic".into(),
            width: Some(1280),
            height: Some(720),
            ssaa: Some(2),
            time_of_day: "night".into(),
            cam: Some(cam_hero),
            look_at: Some(look_hero),
            bloom_strength: 0.78,
            weather: "rain".into(),
            weather_intensity: 1.0,
            watermark: true,
            watermark_text: Some("OURANIX PRO | RAIN PUDDLE REFLECTIONS".into()),
            name: Some("Pavilion_Rain".into()),
            ..Default::default()
        };
        let rain_res = execute_studio_render(
            scene.clone_for_studio(false),
            &vdir,
            &rain_req,
            "verify-rain",
            None,
        )
        .unwrap();
        let _ = fs::copy(
            &rain_res.path,
            vdir.join("11_weather_rain_puddles_night.png"),
        );

        // J) Dynamic Weather 2: Snowy Twilight (sky-exposed frost dusting + drifting bokeh snowflakes)
        let snow_req = StudioRenderRequest {
            mode: "poster".into(),
            quality: "cinematic".into(),
            width: Some(1280),
            height: Some(720),
            ssaa: Some(2),
            time_of_day: "twilight".into(),
            cam: Some(cam_hero),
            look_at: Some(look_hero),
            bloom_strength: 0.62,
            weather: "snow".into(),
            weather_intensity: 1.0,
            watermark: true,
            watermark_text: Some("OURANIX PRO | WINTER SNOWFALL".into()),
            name: Some("Pavilion_Snow".into()),
            ..Default::default()
        };
        let snow_res = execute_studio_render(
            scene.clone_for_studio(false),
            &vdir,
            &snow_req,
            "verify-snow",
            None,
        )
        .unwrap();
        let _ = fs::copy(&snow_res.path, vdir.join("12_weather_snow_twilight.png"));

        // K) Dynamic Weather 3: Summer Night Fireflies (warm pulsing HDR fireflies pre-Bloom!)
        let ff_req = StudioRenderRequest {
            mode: "poster".into(),
            quality: "cinematic".into(),
            width: Some(1280),
            height: Some(720),
            ssaa: Some(2),
            time_of_day: "night".into(),
            cam: Some(cam_hero),
            look_at: Some(look_hero),
            bloom_strength: 0.88,
            weather: "fireflies".into(),
            weather_intensity: 1.15,
            watermark: true,
            watermark_text: Some("OURANIX PRO | SUMMER NIGHT FIREFLIES".into()),
            name: Some("Pavilion_Fireflies".into()),
            ..Default::default()
        };
        let ff_res = execute_studio_render(
            scene.clone_for_studio(false),
            &vdir,
            &ff_req,
            "verify-fireflies",
            None,
        )
        .unwrap();
        let _ = fs::copy(&ff_res.path, vdir.join("13_weather_fireflies_night.png"));

        // L) 9:16 Vertical Shorts Timelapse (720x1280) with Chinese ASS Phase Subtitles + Real WAV BGM!
        let bgm_wav = vdir.join("verify_bgm.wav");
        write_test_sine_wav(&bgm_wav, 3.0);
        let vert_req = StudioRenderRequest {
            mode: "timelapse".into(),
            quality: "cinematic".into(),
            width: Some(720),
            height: Some(1280),
            fps: Some(24),
            duration_sec: Some(2.5),
            ssaa: Some(1),
            time_of_day: "sweep".into(),
            timelapse_strategy: "history".into(),
            weather: "fireflies".into(),
            weather_intensity: 0.9,
            phase_subtitles: true,
            bgm_path: Some(bgm_wav.to_string_lossy().to_string()),
            bgm_volume: 0.72,
            watermark: true,
            name: Some("Pavilion_Vertical_9x16".into()),
            ..Default::default()
        };
        let vert_res = execute_studio_render(
            scene.clone_for_studio(true),
            &vdir,
            &vert_req,
            "verify-vert",
            None,
        )
        .unwrap();
        eprintln!("VERIFY VERTICAL 9:16 SUBTITLES + BGM MP4: {:?}", vert_res);
        if let Some(ff) = find_ffmpeg() {
            let _ = Command::new(&ff)
                .args([
                    "-y",
                    "-ss",
                    "1.80",
                    "-i",
                    &vert_res.path,
                    "-frames:v",
                    "1",
                    &vdir
                        .join("14_vertical_9x16_subtitles_frame.png")
                        .to_string_lossy(),
                ])
                .status();
        }
    }

    let _ = fs::remove_dir_all(&tmp);
}

fn write_test_sine_wav(path: &Path, duration_sec: f32) {
    let sample_rate: u32 = 22050;
    let num_samples = (sample_rate as f32 * duration_sec) as u32;
    let data_bytes = num_samples * 2;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        // Gentle C-major ambient pad chord
        let s = (2.0 * std::f32::consts::PI * 261.63 * t).sin() * 0.22
            + (2.0 * std::f32::consts::PI * 329.63 * t).sin() * 0.16
            + (2.0 * std::f32::consts::PI * 392.00 * t).sin() * 0.14;
        let pcm = (s.clamp(-1.0, 1.0) * 18000.0) as i16;
        buf.extend_from_slice(&pcm.to_le_bytes());
    }
    fs::write(path, buf).unwrap();
}

#[test]
fn test_studio_ultimate_weather_vertical_subtitles_and_bgm() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    crate::gpu::init_gpu(&assets, true);
    let tmp = std::env::temp_dir().join("ouranix_test_v012_studio_ultimate");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    w.name = "WeatherShortsDemo".to_string();
    let stone = w.palette.get_or_insert("stone_bricks");
    let wood = w.palette.get_or_insert("spruce_planks");
    let lant = w.palette.get_or_insert("lantern");

    w.begin_tx("01 地基铺设", false);
    for x in -4..=4 {
        for z in -4..=4 {
            w.set_id(x, 64, z, stone);
        }
    }
    w.commit_tx();

    w.begin_tx("02 主体木构与暖灯", false);
    for x in -2..=2 {
        for z in -2..=2 {
            w.set_id(x, 65, z, wood);
        }
    }
    w.set_id(0, 67, 0, lant);
    w.commit_tx();

    // 1) Dynamic weather poster smoke checks (rain + snow + fireflies)
    for weather in ["rain", "snow", "fireflies"] {
        let req = StudioRenderRequest {
            mode: "poster".into(),
            quality: "cinematic".into(),
            width: Some(320),
            height: Some(180),
            ssaa: Some(1),
            time_of_day: "night".into(),
            weather: weather.into(),
            weather_intensity: 1.0,
            ..Default::default()
        };
        let res = execute_studio_render(
            w.clone_for_studio(false),
            &tmp,
            &req,
            &format!("w-{}", weather),
            None,
        )
        .unwrap();
        assert_eq!(res.status, "done");
        assert!(Path::new(&res.path).is_file());
    }

    // 2) 9:16 Vertical Timelapse MP4 with Chinese ASS phase subtitles + real WAV BGM audio muxing!
    let bgm_wav = tmp.join("test_bgm.wav");
    write_test_sine_wav(&bgm_wav, 2.5);
    let req_v = StudioRenderRequest {
        mode: "timelapse".into(),
        quality: "cinematic".into(),
        width: Some(360),
        height: Some(640),
        fps: Some(12),
        duration_sec: Some(2.0),
        ssaa: Some(1),
        time_of_day: "sweep".into(),
        timelapse_strategy: "history".into(),
        weather: "fireflies".into(),
        weather_intensity: 0.85,
        phase_subtitles: true,
        bgm_path: Some(bgm_wav.to_string_lossy().to_string()),
        bgm_volume: 0.75,
        watermark: true,
        ..Default::default()
    };
    let res_v =
        execute_studio_render(w.clone_for_studio(true), &tmp, &req_v, "v012-vert", None).unwrap();
    assert_eq!(res_v.status, "done");
    assert_eq!(res_v.width, 360);
    assert_eq!(res_v.height, 640);
    assert_eq!(res_v.history_steps, 2);
    assert!(Path::new(&res_v.path).is_file());
    assert!(fs::metadata(&res_v.path).unwrap().len() > 4096);

    // If ffprobe is available, verify BOTH 360x640 video AND AAC audio stream exist in the exported MP4!
    if let Ok(out) = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,width,height",
            "-of",
            "compact=p=0",
            &res_v.path,
        ])
        .output()
        && out.status.success()
    {
        let txt = String::from_utf8_lossy(&out.stdout);
        assert!(
            txt.contains("codec_type=video")
                && txt.contains("width=360")
                && txt.contains("height=640"),
            "Missing 9:16 video stream: {}",
            txt
        );
        assert!(
            txt.contains("codec_type=audio") && txt.contains("codec_name=aac"),
            "Missing muxed AAC BGM audio stream: {}",
            txt
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_studio_pro_max_dof_bloom_watermark_and_keyframes() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    crate::gpu::init_gpu(&assets, true);
    let tmp = std::env::temp_dir().join("ouranix_test_v011_promax");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let mut w = World::new(&assets);
    w.name = "ProMaxDemo".to_string();
    let stone = w.palette.get_or_insert("stone_bricks");
    let lant = w.palette.get_or_insert("lantern");
    for x in -4..=4 {
        for z in -4..=4 {
            w.set_id(x, 64, z, stone);
        }
    }
    w.set_id(0, 66, 0, lant);
    w.set_id(-3, 66, 3, lant);

    // 1) Catmull-Rom Spline sanity: endpoints match and midpoint interpolates smoothly!
    let kfs = vec![
        StudioKeyframe {
            cam: [12.0, 70.0, 12.0],
            look_at: [0.0, 65.0, 0.0],
            fov_deg: Some(46.0),
        },
        StudioKeyframe {
            cam: [0.0, 68.0, 14.0],
            look_at: [0.0, 65.5, 0.0],
            fov_deg: Some(52.0),
        },
        StudioKeyframe {
            cam: [-12.0, 71.0, 10.0],
            look_at: [0.0, 65.0, 0.0],
            fov_deg: Some(48.0),
        },
    ];
    let sp = KeyframeSpline::build(&kfs, 48.0).unwrap();
    let (c0, _, f0) = sp.sample(0.0);
    let (cm, _, fm) = sp.sample(0.5);
    let (c1, _, f1) = sp.sample(1.0);
    assert!((c0[0] - 12.0).abs() < 0.05 && (c1[0] + 12.0).abs() < 0.05);
    assert!(cm[0].abs() < 2.5 && fm > 48.0 && f0 < 47.0 && f1 > 47.0);

    // 2) Poster with Bokeh DOF + True HDR Bloom + Cinema Watermark Pill
    let req = StudioRenderRequest {
        mode: "poster".into(),
        quality: "cinematic".into(),
        width: Some(480),
        height: Some(270),
        ssaa: Some(1),
        time_of_day: "night".into(),
        cam: Some([10.0, 68.0, 10.0]),
        look_at: Some([0.0, 65.5, 0.0]),
        dof_aperture: 0.35,
        bloom_strength: 0.80,
        watermark: true,
        ..Default::default()
    };
    let poster_res =
        execute_studio_render(w.clone_for_studio(false), &tmp, &req, "pm-poster", None).unwrap();
    assert_eq!(poster_res.status, "done");
    assert!(Path::new(&poster_res.path).is_file());

    // 3) Keyframe Fly-Through MP4 (2s @ 15fps = 30 frames)
    let kf_req = StudioRenderRequest {
        mode: "keyframe".into(),
        quality: "cinematic".into(),
        width: Some(320),
        height: Some(180),
        fps: Some(15),
        duration_sec: Some(2.0),
        ssaa: Some(1),
        time_of_day: "sunset".into(),
        bloom_strength: 0.45,
        watermark: true,
        keyframes: kfs,
        ..Default::default()
    };
    let kf_res =
        execute_studio_render(w.clone_for_studio(false), &tmp, &kf_req, "pm-kf", None).unwrap();
    assert_eq!(kf_res.status, "done");
    assert_eq!(kf_res.mode, "keyframe");
    assert_eq!(kf_res.frame_total, 30);
    assert!(Path::new(&kf_res.path).is_file());

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_v141_letterbox_day_to_night_and_camera_path_exports() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp =
        std::env::temp_dir().join(format!("ouranix_test_v141_cam_path_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // 1) 2.35:1 cinema letterbox matte bars on 16:9 buffer
    let (w, h) = (320u32, 180u32);
    let mut buf = vec![200u8; (w * h * 4) as usize];
    let bar_h = apply_cinema_letterbox(&mut buf, w, h);
    assert!(
        (18..=30).contains(&bar_h),
        "Expected ~22px letterbox bar on 320x180, got {}",
        bar_h
    );
    // Top-left matte pixel must be dark black matte; center pixel untouched
    assert_eq!(&buf[0..4], &[4, 6, 10, 255]);
    let mid_idx = (((h / 2) * w + (w / 2)) * 4) as usize;
    assert_eq!(&buf[mid_idx..mid_idx + 4], &[200, 200, 200, 200]);

    // 2) Day-to-night continuous sweep progresses monotonically from day sun_y > 0.4 down to night sun_y < -0.18
    let d2n_req = StudioRenderRequest {
        time_of_day: "day_to_night".into(),
        ..Default::default()
    };
    let s0 = build_render_settings(&d2n_req, 1, 0.0, Some(0.0));
    let sm = build_render_settings(&d2n_req, 1, 5.0, Some(0.5));
    let s1 = build_render_settings(&d2n_req, 1, 10.0, Some(1.0));
    assert!(s0.continuous_sky && s1.continuous_sky);
    let y0 = s0.sun_dir_override.unwrap()[1];
    let ym = sm.sun_dir_override.unwrap()[1];
    let y1 = s1.sun_dir_override.unwrap()[1];
    assert!(
        y0 > 0.50 && ym < y0 && y1 < -0.18,
        "day_to_night must descend smoothly: y0={}, ym={}, y1={}",
        y0,
        ym,
        y1
    );

    // 3) Minecraft Java yaw/pitch coordinate convention verification
    let (yaw_s, pitch_h) = cam_look_to_mc_yaw_pitch([0.0, 64.0, 0.0], [0.0, 64.0, 10.0]);
    assert!(
        yaw_s.abs() < 0.01 && pitch_h.abs() < 0.01,
        "+Z should be yaw=0, pitch=0"
    );
    let (yaw_e, _) = cam_look_to_mc_yaw_pitch([0.0, 64.0, 0.0], [10.0, 64.0, 0.0]);
    assert!(
        (yaw_e + 90.0).abs() < 0.01,
        "+X should be yaw=-90, got {}",
        yaw_e
    );
    let (_, pitch_down) = cam_look_to_mc_yaw_pitch([0.0, 74.0, 0.0], [0.0, 64.0, 0.0]);
    assert!(
        (pitch_down - 90.0).abs() < 0.01,
        "-Y should be pitch=+90, got {}",
        pitch_down
    );

    // 4) Export all camera path formats (replaymod, cinedirector, mcfunction, all ZIP) + auto-orbit fallback
    let mut world = World::new(&assets);
    world.name = "CameraPathTest".to_string();
    let stone = world.palette.get_or_insert("stone_bricks");
    for x in -4..=4 {
        for z in -4..=4 {
            world.set_id(x, 64, z, stone);
        }
    }
    let kfs = vec![
        StudioKeyframe {
            cam: [18.0, 76.0, 18.0],
            look_at: [0.0, 66.0, 0.0],
            fov_deg: Some(46.0),
        },
        StudioKeyframe {
            cam: [-18.0, 78.0, 16.0],
            look_at: [0.0, 66.0, 0.0],
            fov_deg: Some(50.0),
        },
        StudioKeyframe {
            cam: [-16.0, 72.0, -18.0],
            look_at: [0.0, 66.0, 0.0],
            fov_deg: Some(48.0),
        },
    ];

    let r_rm = export_camera_path(
        &CameraPathExportRequest {
            keyframes: kfs.clone(),
            duration_sec: 10.0,
            fps: 30,
            format: "replaymod".into(),
            fov_deg: Some(48.0),
            name: Some("SeleneTest".into()),
        },
        Some(&world),
        &tmp,
    )
    .unwrap();
    let rm_txt = fs::read_to_string(&r_rm.path).unwrap();
    assert!(rm_txt.contains("catmull-rom-spline") && rm_txt.contains("camera:position"));

    let r_cd = export_camera_path(
        &CameraPathExportRequest {
            keyframes: kfs.clone(),
            duration_sec: 6.0,
            fps: 20,
            format: "cinedirector".into(),
            fov_deg: Some(48.0),
            name: Some("SeleneTest".into()),
        },
        Some(&world),
        &tmp,
    )
    .unwrap();
    let cd_txt = fs::read_to_string(&r_cd.path).unwrap();
    assert!(cd_txt.contains("ouranix.camera_path.v1") && cd_txt.contains("\"samples\""));

    let r_mcf = export_camera_path(
        &CameraPathExportRequest {
            keyframes: kfs,
            duration_sec: 4.0,
            fps: 20,
            format: "mcfunction".into(),
            fov_deg: Some(48.0),
            name: Some("SeleneTest".into()),
        },
        Some(&world),
        &tmp,
    )
    .unwrap();
    let mcf_txt = fs::read_to_string(&r_mcf.path).unwrap();
    assert!(mcf_txt.contains("ouranix_cam=0") && mcf_txt.contains("run tp @s "));

    // Auto-orbit fallback with empty keyframes -> full ZIP bundle
    let r_all = export_camera_path(
        &CameraPathExportRequest {
            keyframes: Vec::new(),
            duration_sec: 8.0,
            fps: 30,
            format: "all".into(),
            fov_deg: None,
            name: None,
        },
        Some(&world),
        &tmp,
    )
    .unwrap();
    assert!(r_all.filename.ends_with(".zip"));
    assert_eq!(r_all.keyframe_count, 5);
    assert_eq!(r_all.files_included.len(), 4);
    assert!(fs::metadata(&r_all.path).unwrap().len() > 512);

    let _ = fs::remove_dir_all(&tmp);
}
