// SPDX-FileCopyrightText: © 2026 The VictiDE authors
// SPDX-License-Identifier: MIT

//! In-process round trips: a wayland-server display in a thread and a
//! wayland-client connection, joined by a socketpair. The server here is a
//! test double that records what it receives; it is not limen.

#![cfg(all(feature = "client", feature = "server"))]

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Runs a server display with the given globals in a thread until `stop` is
/// set, then returns its state.
struct TestServer<S> {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<S>>,
}

impl<S: Send + 'static> TestServer<S> {
    fn start(
        state: S,
        setup: impl FnOnce(&wayland_server::DisplayHandle) + Send + 'static,
        sockets: Vec<UnixStream>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let thread = thread::spawn(move || {
            let mut state = state;
            let mut display = wayland_server::Display::<S>::new().expect("cannot create display");
            let mut handle = display.handle();
            setup(&handle);
            for socket in sockets {
                handle
                    .insert_client(socket, Arc::new(NoClientData))
                    .expect("cannot insert client");
            }
            while !thread_stop.load(Ordering::Acquire) {
                display.dispatch_clients(&mut state).expect("dispatch failed");
                display.flush_clients().expect("flush failed");
                thread::sleep(Duration::from_millis(1));
            }
            state
        });
        TestServer {
            stop,
            thread: Some(thread),
        }
    }

    fn finish(mut self) -> S {
        self.stop.store(true, Ordering::Release);
        self.thread.take().unwrap().join().expect("server thread panicked")
    }
}

impl<S> Drop for TestServer<S> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

struct NoClientData;

impl wayland_server::backend::ClientData for NoClientData {}

mod materials {
    use super::*;

    use limen_protocols::materials::{client, server};
    use wayland_client::protocol::{wl_compositor, wl_registry, wl_surface};
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, globals::GlobalListContents};
    use wayland_server::Resource;
    use wayland_server::protocol::{wl_compositor as s_wl_compositor, wl_surface as s_wl_surface};

    use client::limen_material_group_v1::LimenMaterialGroupV1;
    use client::limen_material_manager_v1::{self as c_manager, LimenMaterialManagerV1};
    use client::limen_material_region_v1::LimenMaterialRegionV1;
    use client::limen_material_shader_v1::{self as c_shader, LimenMaterialShaderV1};
    use client::limen_surface_materials_v1::LimenSurfaceMaterialsV1;
    use server::limen_material_group_v1 as s_group;
    use server::limen_material_manager_v1 as s_manager;
    use server::limen_material_region_v1 as s_region;
    use server::limen_material_shader_v1 as s_shader;
    use server::limen_surface_materials_v1 as s_materials;

    /// One region as the test server sees it.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct Region {
        rect: (f64, f64, f64, f64),
        radii: [f64; 4],
        opacity: f64,
        blur: f64,
        refraction: (f64, f64),
        frost: f64,
        tint: (u32, u32, u32, u32, f64),
        rim_light: (f64, f64),
        /// Saturation and vibrance (version 3).
        saturation: (f64, f64),
        /// Luminance floor and ceiling, sRGB-encoded grey levels (version 3).
        luminance_range: (u32, u32),
        /// The group's number (in the order the groups were made) and the
        /// fillet (version 4).
        group: Option<(u32, f64)>,
        /// The shader's number (in the order they were made), or none
        /// (version 5).
        shader: Option<u32>,
        /// Parameters set: index, the four values as sent, and whether it
        /// was a colour (version 5).
        parameters: Vec<(u32, [u32; 4], bool)>,
    }

    /// Double-buffered like a compositor would: requests go to `pending`,
    /// wl_surface.commit moves it to `committed`.
    #[derive(Default)]
    struct Server {
        pending: Option<Region>,
        committed: Vec<Region>,
        commits: u32,
        groups: u32,
        /// Shaders made: name, source and flags (version 5).
        shaders: Vec<(String, String, u32)>,
    }

    impl wayland_server::GlobalDispatch<s_wl_compositor::WlCompositor, ()> for Server {
        fn bind(
            _: &mut Self,
            _: &wayland_server::DisplayHandle,
            _: &wayland_server::Client,
            resource: wayland_server::New<s_wl_compositor::WlCompositor>,
            _: &(),
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            init.init(resource, ());
        }
    }

    impl wayland_server::Dispatch<s_wl_compositor::WlCompositor, ()> for Server {
        fn request(
            _: &mut Self,
            _: &wayland_server::Client,
            _: &s_wl_compositor::WlCompositor,
            request: s_wl_compositor::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            if let s_wl_compositor::Request::CreateSurface { id } = request {
                init.init(id, ());
            }
        }
    }

    impl wayland_server::Dispatch<s_wl_surface::WlSurface, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            _: &s_wl_surface::WlSurface,
            request: s_wl_surface::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            _: &mut wayland_server::DataInit<'_, Self>,
        ) {
            if let s_wl_surface::Request::Commit = request {
                state.commits += 1;
                if let Some(region) = state.pending.take() {
                    state.committed.push(region);
                }
            }
        }
    }

    impl wayland_server::GlobalDispatch<s_manager::LimenMaterialManagerV1, ()> for Server {
        fn bind(
            _: &mut Self,
            _: &wayland_server::DisplayHandle,
            _: &wayland_server::Client,
            resource: wayland_server::New<s_manager::LimenMaterialManagerV1>,
            _: &(),
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            let manager = init.init(resource, ());
            if manager.version() >= 2 {
                manager.capabilities(s_manager::Capabilities::NestedPopups);
            }
            manager.contrast(s_manager::Contrast::Normal, 0x2020_2020, 0x2020_2020, 0x2020_2020);
        }
    }

    impl wayland_server::Dispatch<s_manager::LimenMaterialManagerV1, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            _: &s_manager::LimenMaterialManagerV1,
            request: s_manager::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                s_manager::Request::GetSurfaceMaterials { id, surface: _ } => {
                    init.init(id, ());
                }
                s_manager::Request::CreateShader {
                    id,
                    name,
                    source,
                    size,
                    flags,
                } => {
                    use std::io::Read;
                    let shader = init.init(id, state.shaders.len() as u32);
                    let mut text = String::new();
                    std::fs::File::from(source)
                        .take(u64::from(size))
                        .read_to_string(&mut text)
                        .unwrap();
                    // A double: anything with the function is fine.
                    if text.contains("fn material(") {
                        shader.ready();
                    } else {
                        shader.failed("no `fn material`".into());
                    }
                    let flags = flags.into_result().map_or(0, |f| f.bits());
                    state.shaders.push((name, text, flags));
                }
                s_manager::Request::Destroy => {}
                _ => unreachable!(),
            }
        }
    }

    impl wayland_server::Dispatch<s_materials::LimenSurfaceMaterialsV1, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            _: &s_materials::LimenSurfaceMaterialsV1,
            request: s_materials::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                s_materials::Request::GetRegion { id } => {
                    init.init(id, ());
                    state.pending = Some(Region {
                        opacity: 1.0,
                        ..Region::default()
                    });
                }
                s_materials::Request::GetGroup { id } => {
                    init.init(id, state.groups);
                    state.groups += 1;
                }
                s_materials::Request::Destroy => {}
                _ => unreachable!(),
            }
        }
    }

    impl wayland_server::Dispatch<s_group::LimenMaterialGroupV1, u32> for Server {
        fn request(
            _: &mut Self,
            _: &wayland_server::Client,
            _: &s_group::LimenMaterialGroupV1,
            request: s_group::Request,
            _: &u32,
            _: &wayland_server::DisplayHandle,
            _: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                s_group::Request::Destroy => {}
                _ => unreachable!(),
            }
        }
    }

    impl wayland_server::Dispatch<s_shader::LimenMaterialShaderV1, u32> for Server {
        fn request(
            _: &mut Self,
            _: &wayland_server::Client,
            _: &s_shader::LimenMaterialShaderV1,
            request: s_shader::Request,
            _: &u32,
            _: &wayland_server::DisplayHandle,
            _: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                s_shader::Request::Destroy => {}
                _ => unreachable!(),
            }
        }
    }

    impl wayland_server::Dispatch<s_region::LimenMaterialRegionV1, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            _: &s_region::LimenMaterialRegionV1,
            request: s_region::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            _: &mut wayland_server::DataInit<'_, Self>,
        ) {
            let region = state.pending.get_or_insert_with(Region::default);
            match request {
                s_region::Request::SetRoundedRect {
                    x,
                    y,
                    width,
                    height,
                    radius_top_left,
                    radius_top_right,
                    radius_bottom_right,
                    radius_bottom_left,
                } => {
                    region.rect = (x, y, width, height);
                    region.radii = [
                        radius_top_left,
                        radius_top_right,
                        radius_bottom_right,
                        radius_bottom_left,
                    ];
                }
                s_region::Request::SetOpacity { opacity } => region.opacity = opacity,
                s_region::Request::SetBlur { radius } => region.blur = radius,
                s_region::Request::SetRefraction { depth, width } => region.refraction = (depth, width),
                s_region::Request::SetFrost { amount } => region.frost = amount,
                s_region::Request::SetTint {
                    red,
                    green,
                    blue,
                    alpha,
                    amount,
                } => {
                    region.tint = (red, green, blue, alpha, amount);
                }
                s_region::Request::SetRimLight { intensity, width } => region.rim_light = (intensity, width),
                s_region::Request::SetGroup { group, fillet } => {
                    region.group = group.map(|g| (*g.data::<u32>().unwrap(), fillet));
                }
                s_region::Request::SetSaturation { saturation, vibrance } => {
                    region.saturation = (saturation, vibrance);
                }
                s_region::Request::SetLuminanceRange { floor, ceiling } => {
                    region.luminance_range = (floor, ceiling);
                }
                s_region::Request::SetShader { shader } => {
                    region.shader = shader.map(|s| *s.data::<u32>().unwrap());
                }
                s_region::Request::SetParameter { index, x, y, z, w } => {
                    region.parameters.push((index, [x, y, z, w], false));
                }
                s_region::Request::SetParameterColour {
                    index,
                    red,
                    green,
                    blue,
                    alpha,
                } => {
                    region.parameters.push((index, [red, green, blue, alpha], true));
                }
                s_region::Request::Destroy => {}
                _ => unreachable!(),
            }
        }
    }

    #[derive(Default)]
    struct Client {
        contrast: Option<(c_manager::Contrast, [u32; 3])>,
        /// The capabilities events, in order.
        capabilities: Vec<c_manager::Capabilities>,
        /// What the shaders heard, by the number given at creation: `None`
        /// for ready, the message for failed (version 5).
        shaders: Vec<(u32, Option<String>)>,
    }

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Client {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<LimenMaterialManagerV1, ()> for Client {
        fn event(
            state: &mut Self,
            _: &LimenMaterialManagerV1,
            event: c_manager::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                c_manager::Event::Contrast {
                    contrast: WEnum::Value(contrast),
                    fill_red,
                    fill_green,
                    fill_blue,
                } => {
                    assert!(state.contrast.is_none(), "contrast came before capabilities");
                    state.contrast = Some((contrast, [fill_red, fill_green, fill_blue]));
                }
                c_manager::Event::Capabilities {
                    capabilities: WEnum::Value(capabilities),
                } => state.capabilities.push(capabilities),
                _ => {}
            }
        }
    }

    wayland_client::delegate_noop!(Client: ignore wl_compositor::WlCompositor);
    wayland_client::delegate_noop!(Client: ignore wl_surface::WlSurface);
    wayland_client::delegate_noop!(Client: LimenSurfaceMaterialsV1);
    wayland_client::delegate_noop!(Client: LimenMaterialRegionV1);
    wayland_client::delegate_noop!(Client: LimenMaterialGroupV1);

    impl Dispatch<LimenMaterialShaderV1, u32> for Client {
        fn event(
            state: &mut Self,
            _: &LimenMaterialShaderV1,
            event: c_shader::Event,
            number: &u32,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                c_shader::Event::Ready => state.shaders.push((*number, None)),
                c_shader::Event::Failed { message } => state.shaders.push((*number, Some(message))),
                _ => {}
            }
        }
    }

    /// A file holding `text`, opened for reading, as a client hands a
    /// source over.
    fn source_file(name: &str, text: &str) -> std::fs::File {
        let path = std::env::temp_dir().join(format!("limen-protocols-{}-{name}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        file
    }

    /// Version 5: shaders made from a file descriptor, answered with ready
    /// or failed, and a region drawn with one, with its parameters.
    #[test]
    fn a_shader_reaches_the_server() {
        use std::os::fd::AsFd;

        let (client_socket, server_socket) = UnixStream::pair().unwrap();
        let server = TestServer::start(
            Server::default(),
            |handle| {
                handle.create_global::<Server, s_wl_compositor::WlCompositor, ()>(6, ());
                handle.create_global::<Server, s_manager::LimenMaterialManagerV1, ()>(
                    limen_protocols::materials::VERSION,
                    (),
                );
            },
            vec![server_socket],
        );

        let conn = Connection::from_socket(client_socket).unwrap();
        let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Client>(&conn).unwrap();
        let qh = queue.handle();
        let mut client = Client::default();

        let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let manager: LimenMaterialManagerV1 = globals.bind(&qh, 1..=5, ()).unwrap();
        assert_eq!(manager.version(), 5);
        let good = "fn material(m: MaterialIn) -> vec4<f32> {\n    return backdrop(m.position);\n}\n";
        // Only `size` bytes are the source: what follows is not read.
        let padded = format!("{good}garbage");
        let file = source_file("good", &padded);
        let shader = manager.create_shader(
            "invert.wgsl".into(),
            file.as_fd(),
            good.len() as u32,
            c_manager::ShaderFlags::Animated | c_manager::ShaderFlags::Pointer,
            &qh,
            0,
        );
        let file = source_file("bad", "fn shade() {}");
        let _bad = manager.create_shader(
            "bad.wgsl".into(),
            file.as_fd(),
            13,
            c_manager::ShaderFlags::None,
            &qh,
            1,
        );
        let surface = compositor.create_surface(&qh, ());
        let materials = manager.get_surface_materials(&surface, &qh, ());
        let region = materials.get_region(&qh, ());
        region.set_rounded_rect(0.0, 0.0, 100.0, 50.0, 8.0, 8.0, 8.0, 8.0);
        region.set_shader(Some(&shader));
        region.set_parameter(7, 0.25f32.to_bits(), (-3.5f32).to_bits(), 1e7f32.to_bits(), 0);
        region.set_parameter_colour(0, 0xffff_ffff, 0x8000_0000, 0, 0x4000_0000);
        surface.commit();
        queue.roundtrip(&mut client).unwrap();
        queue.roundtrip(&mut client).unwrap();

        client.shaders.sort_by_key(|s| s.0);
        assert_eq!(
            client.shaders,
            vec![(0, None), (1, Some("no `fn material`".to_owned()))]
        );

        let server = server.finish();
        assert_eq!(
            server.shaders,
            vec![
                ("invert.wgsl".to_owned(), good.to_owned(), 3),
                ("bad.wgsl".to_owned(), "fn shade() {}".to_owned(), 0),
            ]
        );
        assert_eq!(server.committed.len(), 1);
        let committed = &server.committed[0];
        assert_eq!(committed.shader, Some(0));
        assert_eq!(
            committed.parameters,
            vec![
                (7, [0.25f32.to_bits(), (-3.5f32).to_bits(), 1e7f32.to_bits(), 0], false),
                (0, [0xffff_ffff, 0x8000_0000, 0, 0x4000_0000], true),
            ]
        );
    }

    /// Version 6: the `paced` flag reaches the server with `animated`, and
    /// a region bound at 6 sets parameters past 127.
    #[test]
    fn a_paced_shader_and_parameters_past_127_reach_the_server() {
        use std::os::fd::AsFd;

        let (client_socket, server_socket) = UnixStream::pair().unwrap();
        let server = TestServer::start(
            Server::default(),
            |handle| {
                handle.create_global::<Server, s_wl_compositor::WlCompositor, ()>(6, ());
                handle.create_global::<Server, s_manager::LimenMaterialManagerV1, ()>(
                    limen_protocols::materials::VERSION,
                    (),
                );
            },
            vec![server_socket],
        );

        let conn = Connection::from_socket(client_socket).unwrap();
        let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Client>(&conn).unwrap();
        let qh = queue.handle();
        let mut client = Client::default();

        let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let manager: LimenMaterialManagerV1 = globals.bind(&qh, 1..=6, ()).unwrap();
        assert_eq!(manager.version(), 6);
        assert_eq!(limen_protocols::materials::shader::parameters(manager.version()), 256);
        assert_eq!(limen_protocols::materials::shader::parameters(5), 128);
        assert_eq!(limen_protocols::materials::shader::parameters(4), 0);
        let source = "const MATERIAL_FPS: f32 = 20.0;\nfn material(m: MaterialIn) -> vec4<f32> {\n    return vec4<f32>(fract(material_time()));\n}\n";
        let file = source_file("paced", source);
        let shader = manager.create_shader(
            "paced.wgsl".into(),
            file.as_fd(),
            source.len() as u32,
            c_manager::ShaderFlags::Animated | c_manager::ShaderFlags::Paced,
            &qh,
            0,
        );
        let surface = compositor.create_surface(&qh, ());
        let materials = manager.get_surface_materials(&surface, &qh, ());
        let region = materials.get_region(&qh, ());
        region.set_rounded_rect(0.0, 0.0, 100.0, 50.0, 0.0, 0.0, 0.0, 0.0);
        region.set_shader(Some(&shader));
        region.set_parameter(255, 1.5f32.to_bits(), 0, 0, 0);
        surface.commit();
        queue.roundtrip(&mut client).unwrap();
        queue.roundtrip(&mut client).unwrap();
        assert_eq!(client.shaders, vec![(0, None)]);

        let server = server.finish();
        assert_eq!(server.shaders, vec![("paced.wgsl".to_owned(), source.to_owned(), 5)]);
        assert_eq!(c_manager::ShaderFlags::Paced.bits(), 4);
        assert_eq!(
            server.committed[0].parameters,
            vec![(255, [1.5f32.to_bits(), 0, 0, 0], false)]
        );
    }

    /// The version-6 interface checks a shader that reads the time where
    /// there is no `MaterialIn`, and a version-5 client stands it still.
    #[test]
    fn material_time_is_in_the_interface() {
        use limen_protocols::materials::shader;
        assert!(shader::CHECK_STUBS.contains(shader::TIME));
        assert!(shader::TIME_STANDS.contains(shader::TIME));
        assert!(shader::RESERVED.contains(&"material_time"));
        assert!(shader::INTERFACE.contains("MATERIAL_PARAMETERS: u32 = 256u"));
    }

    #[test]
    fn one_region_reaches_the_server() {
        let (client_socket, server_socket) = UnixStream::pair().unwrap();
        let server = TestServer::start(
            Server::default(),
            |handle| {
                handle.create_global::<Server, s_wl_compositor::WlCompositor, ()>(6, ());
                handle.create_global::<Server, s_manager::LimenMaterialManagerV1, ()>(3, ());
            },
            vec![server_socket],
        );

        let conn = Connection::from_socket(client_socket).unwrap();
        let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Client>(&conn).unwrap();
        let qh = queue.handle();
        let mut client = Client::default();

        let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let manager: LimenMaterialManagerV1 = globals.bind(&qh, 1..=3, ()).unwrap();
        assert_eq!(manager.version(), 3);
        let surface = compositor.create_surface(&qh, ());
        let materials = manager.get_surface_materials(&surface, &qh, ());
        let region = materials.get_region(&qh, ());
        region.set_rounded_rect(10.5, 20.25, 300.0, 39.75, 12.0, 12.0, 0.0, 6.5);
        region.set_opacity(0.5);
        region.set_blur(24.5);
        region.set_refraction(8.0, 16.25);
        region.set_frost(0.25);
        region.set_tint(0x1000_0000, 0x2000_0000, 0x3000_0000, 0xffff_ffff, 0.5);
        region.set_rim_light(0.75, 1.5);
        region.set_saturation(1.25, 0.5);
        region.set_luminance_range(0x1000_0000, 0x7705_4d63);
        surface.commit();
        queue.roundtrip(&mut client).unwrap();

        assert_eq!(client.contrast, Some((c_manager::Contrast::Normal, [0x2020_2020; 3])));
        assert_eq!(client.capabilities, [c_manager::Capabilities::NestedPopups]);

        let server = server.finish();
        assert_eq!(server.commits, 1);
        assert!(server.pending.is_none(), "the region was not applied on commit");
        assert_eq!(
            server.committed,
            vec![Region {
                rect: (10.5, 20.25, 300.0, 39.75),
                radii: [12.0, 12.0, 0.0, 6.5],
                opacity: 0.5,
                blur: 24.5,
                refraction: (8.0, 16.25),
                frost: 0.25,
                tint: (0x1000_0000, 0x2000_0000, 0x3000_0000, 0xffff_ffff, 0.5),
                rim_light: (0.75, 1.5),
                saturation: (1.25, 0.5),
                luminance_range: (0x1000_0000, 0x7705_4d63),
                group: None,
                shader: None,
                parameters: Vec::new(),
            }]
        );
    }

    /// Version 4: a group made by the surface's materials object, and a
    /// region joining it with its fillet.
    #[test]
    fn a_group_reaches_the_server() {
        let (client_socket, server_socket) = UnixStream::pair().unwrap();
        let server = TestServer::start(
            Server::default(),
            |handle| {
                handle.create_global::<Server, s_wl_compositor::WlCompositor, ()>(6, ());
                handle.create_global::<Server, s_manager::LimenMaterialManagerV1, ()>(
                    limen_protocols::materials::VERSION,
                    (),
                );
            },
            vec![server_socket],
        );

        let conn = Connection::from_socket(client_socket).unwrap();
        let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Client>(&conn).unwrap();
        let qh = queue.handle();
        let mut client = Client::default();

        let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 1..=6, ()).unwrap();
        let manager: LimenMaterialManagerV1 = globals.bind(&qh, 1..=4, ()).unwrap();
        assert_eq!(manager.version(), 4);
        let surface = compositor.create_surface(&qh, ());
        let materials = manager.get_surface_materials(&surface, &qh, ());
        let _unused = materials.get_group(&qh, ());
        let group = materials.get_group(&qh, ());
        let region = materials.get_region(&qh, ());
        region.set_rounded_rect(0.0, 30.0, 40.0, 8.5, 0.0, 0.0, 0.0, 0.0);
        region.set_group(Some(&group), 10.25);
        surface.commit();
        queue.roundtrip(&mut client).unwrap();
        assert_eq!(client.capabilities, [c_manager::Capabilities::NestedPopups]);

        let server = server.finish();
        assert_eq!(server.groups, 2);
        assert_eq!(server.committed.len(), 1);
        assert_eq!(server.committed[0].group, Some((1, 10.25)));
        assert_eq!(server.committed[0].rect, (0.0, 30.0, 40.0, 8.5));
    }

    /// A client of the first version (before the sixth revision), or one of
    /// a compositor that advertises only version 1, hears no capabilities;
    /// the rest works as before.
    #[test]
    fn version_1_hears_no_capabilities() {
        for (advertised, wanted) in [(2, 1..=1), (1, 1..=2)] {
            let (client_socket, server_socket) = UnixStream::pair().unwrap();
            let server = TestServer::start(
                Server::default(),
                move |handle| {
                    handle.create_global::<Server, s_manager::LimenMaterialManagerV1, ()>(advertised, ());
                },
                vec![server_socket],
            );
            let conn = Connection::from_socket(client_socket).unwrap();
            let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Client>(&conn).unwrap();
            let mut client = Client::default();
            let manager: LimenMaterialManagerV1 = globals.bind(&queue.handle(), wanted, ()).unwrap();
            assert_eq!(manager.version(), 1);
            queue.roundtrip(&mut client).unwrap();
            assert!(client.capabilities.is_empty());
            assert_eq!(client.contrast, Some((c_manager::Contrast::Normal, [0x2020_2020; 3])));
            server.finish();
        }
    }
}

mod window_management {
    use super::*;

    use limen_protocols::window_management::{client, server};
    use wayland_client::protocol::wl_registry;
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, globals::GlobalListContents};
    use wayland_server::Resource;

    use client::limen_key_binding_v1::{self as c_key_binding, LimenKeyBindingV1};
    use client::limen_node_v1::{self as c_node, LimenNodeV1};
    use client::limen_output_v1::{self as c_output, LimenOutputV1};
    use client::limen_seat_v1::{self as c_seat, LimenSeatV1};
    use client::limen_window_manager_v1::{self as c_manager, LimenWindowManagerV1};
    use client::limen_window_v1::{self as c_window, LimenWindowV1};
    use server::limen_key_binding_v1 as s_key_binding;
    use server::limen_node_v1 as s_node;
    use server::limen_output_v1 as s_output;
    use server::limen_seat_v1 as s_seat;
    use server::limen_window_manager_v1 as s_manager;
    use server::limen_window_v1 as s_window;
    use wayland_client::WEnum;

    /// XF86AudioMute, a key that types no character.
    const AUDIO_MUTE: u32 = 0x1008_ff12;

    /// The revision both sides of these tests speak: the global's version.
    const REVISION: u32 = 6;

    /// A window manager compositor double: one window, one update, and a log
    /// of what the window manager asked for.
    #[derive(Default)]
    struct Server {
        bound: bool,
        in_update: bool,
        log: Vec<String>,
    }

    impl wayland_server::GlobalDispatch<s_manager::LimenWindowManagerV1, ()> for Server {
        fn bind(
            state: &mut Self,
            handle: &wayland_server::DisplayHandle,
            client: &wayland_server::Client,
            resource: wayland_server::New<s_manager::LimenWindowManagerV1>,
            _: &(),
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            let manager = init.init(resource, ());
            if manager.version() != REVISION {
                manager.post_error(
                    s_manager::Error::Revision,
                    format!(
                        "this compositor speaks revision {REVISION}, the window manager bound version {}",
                        manager.version()
                    ),
                );
                return;
            }
            if state.bound {
                manager.post_error(s_manager::Error::AlreadyBound, "a window manager is already bound");
                return;
            }
            state.bound = true;
            manager.capabilities(s_manager::Capabilities::NestedPopups);
            let window = client
                .create_resource::<s_window::LimenWindowV1, (), Self>(handle, manager.version(), ())
                .unwrap();
            manager.window(&window);
            window.identifier("w1".into());
            window.pid(4242, 1000, 100);
            window.capture_identifier("Zq0aB7".into());
            window.app_id(Some("foot".into()));
            window.title(None);
            window.dimensions(800, 600, 0);
            window.current_node(40, 30, 0, 0, 1.0, 0.75, 1);
            window.current_clip(0, 0, 800, 600, 8.0, 8.0, 8.0, 8.0);
            let seat = client
                .create_resource::<s_seat::LimenSeatV1, (), Self>(handle, manager.version(), ())
                .unwrap();
            manager.seat(&seat);
            let output = client
                .create_resource::<s_output::LimenOutputV1, (), Self>(handle, manager.version(), ())
                .unwrap();
            manager.output(&output);
            output.scale(150);
            seat.wl_seat(7);
            seat.keyboard_layouts(1);
            seat.keyboard_layout_name(0, "English (US)".into());
            seat.keyboard_layout(0);
            seat.keyboard_locks(s_seat::KeyboardLocks::CapsLock | s_seat::KeyboardLocks::NumLock);
            seat.switch_toggled(s_seat::SwitchKind::Lid, s_seat::SwitchState::On);
            seat.switch_toggled(s_seat::SwitchKind::TabletMode, s_seat::SwitchState::Off);
            seat.pointer_region(
                2,
                s_seat::PointerRegionBlock::Buttons | s_seat::PointerRegionBlock::Locked,
            );
            state.in_update = true;
            manager.update_start();
        }
    }

    impl wayland_server::Dispatch<s_manager::LimenWindowManagerV1, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            manager: &s_manager::LimenWindowManagerV1,
            request: s_manager::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                s_manager::Request::UpdateFinish => {
                    if !state.in_update {
                        manager.post_error(s_manager::Error::SequenceOrder, "no update in progress");
                        return;
                    }
                    state.in_update = false;
                    state.log.push("update_finish".into());
                }
                s_manager::Request::GetGroup { id } => {
                    init.init(id, ());
                    state.log.push("get_group".into());
                }
                _ => {}
            }
        }
    }

    impl wayland_server::Dispatch<s_window::LimenWindowV1, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            _: &s_window::LimenWindowV1,
            request: s_window::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            match request {
                s_window::Request::ProposeSize { width, height, serial } => {
                    state.log.push(format!("propose_size {width}x{height} #{serial}"));
                }
                s_window::Request::GetNode { id } => {
                    init.init(id, ());
                    state.log.push("get_node".into());
                }
                other => state.log.push(format!("window {other:?}")),
            }
        }
    }

    impl wayland_server::Dispatch<s_seat::LimenSeatV1, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            _: &s_seat::LimenSeatV1,
            request: s_seat::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            init: &mut wayland_server::DataInit<'_, Self>,
        ) {
            let entry = match request {
                s_seat::Request::GetKeyBinding { id, keysym, modifiers } => {
                    init.init(id, ());
                    let modifiers = modifiers.into_result().unwrap();
                    format!("get_key_binding {keysym:#x} {}", modifiers.bits())
                }
                s_seat::Request::ToggleShortcutsInhibitor => "toggle_shortcuts_inhibitor".into(),
                s_seat::Request::SetPointerRegions { regions } => {
                    let numbers: Vec<String> = regions
                        .chunks_exact(4)
                        .map(|b| i32::from_ne_bytes([b[0], b[1], b[2], b[3]]).to_string())
                        .collect();
                    format!("set_pointer_regions {}", numbers.join(","))
                }
                s_seat::Request::SetKeyRemaps { rules } => {
                    let numbers: Vec<String> = rules
                        .chunks_exact(4)
                        .map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]).to_string())
                        .collect();
                    format!("set_key_remaps {}", numbers.join(","))
                }
                other => format!("seat {other:?}"),
            };
            state.log.push(entry);
        }
    }

    impl wayland_server::Dispatch<s_key_binding::LimenKeyBindingV1, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            _: &s_key_binding::LimenKeyBindingV1,
            request: s_key_binding::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            _: &mut wayland_server::DataInit<'_, Self>,
        ) {
            let entry = match request {
                s_key_binding::Request::SetSwitches { flags } => {
                    format!("set_switches {}", flags.into_result().unwrap().bits())
                }
                s_key_binding::Request::Enable => "enable".into(),
                other => format!("key binding {other:?}"),
            };
            state.log.push(entry);
        }
    }

    impl wayland_server::Dispatch<s_output::LimenOutputV1, ()> for Server {
        fn request(
            _: &mut Self,
            _: &wayland_server::Client,
            _: &s_output::LimenOutputV1,
            _: s_output::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            _: &mut wayland_server::DataInit<'_, Self>,
        ) {
        }
    }

    impl wayland_server::Dispatch<s_node::LimenNodeV1, ()> for Server {
        fn request(
            state: &mut Self,
            _: &wayland_server::Client,
            _: &s_node::LimenNodeV1,
            request: s_node::Request,
            _: &(),
            _: &wayland_server::DisplayHandle,
            _: &mut wayland_server::DataInit<'_, Self>,
        ) {
            let entry = match request {
                s_node::Request::SetPosition { x, y } => format!("set_position {x},{y}"),
                s_node::Request::SetGroup { group } => format!("set_group {}", group.is_some()),
                s_node::Request::SetMotionSpring {
                    properties,
                    stiffness,
                    damping_ratio,
                } => {
                    let properties = properties.into_result().unwrap();
                    format!("spring {} {stiffness} {damping_ratio}", properties.bits())
                }
                other => format!("node {other:?}"),
            };
            state.log.push(entry);
        }
    }

    /// A minimal window manager: proposes a size and places the one window.
    #[derive(Default)]
    struct Wm {
        /// The events of the manager before the first window, by name.
        first_events: Vec<&'static str>,
        capabilities: Option<c_manager::Capabilities>,
        windows: Vec<LimenWindowV1>,
        outputs: Vec<LimenOutputV1>,
        scales: Vec<u32>,
        app_ids: Vec<Option<String>>,
        dimensions: Option<(i32, i32, u32)>,
        current: Option<(i32, i32, i32, i32, f64, f64, u32)>,
        current_clip: Option<(i32, i32, i32, i32)>,
        nodes: Vec<LimenNodeV1>,
        pids: Vec<(i32, u32, u32)>,
        capture_ids: Vec<String>,
        seats: Vec<LimenSeatV1>,
        keyboard_locks: Option<c_seat::KeyboardLocks>,
        switches: Vec<(c_seat::SwitchKind, c_seat::SwitchState)>,
        pointer_region: Option<(u32, c_seat::PointerRegionBlock)>,
        key_bindings: Vec<LimenKeyBindingV1>,
        updates: u32,
    }

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Wm {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<LimenWindowManagerV1, ()> for Wm {
        fn event(
            state: &mut Self,
            manager: &LimenWindowManagerV1,
            event: c_manager::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if state.windows.is_empty() {
                state.first_events.push(match &event {
                    c_manager::Event::Capabilities { .. } => "capabilities",
                    c_manager::Event::Window { .. } => "window",
                    _ => "other",
                });
            }
            match event {
                c_manager::Event::Capabilities {
                    capabilities: WEnum::Value(capabilities),
                } => state.capabilities = Some(capabilities),
                c_manager::Event::Window { id } => state.windows.push(id),
                c_manager::Event::Output { id } => state.outputs.push(id),
                c_manager::Event::Seat { id } => state.seats.push(id),
                c_manager::Event::UpdateStart => {
                    state.updates += 1;
                    let group = manager.get_group(qh, ());
                    for window in &state.windows {
                        window.propose_size(640, 480, 1);
                        let node = window.get_node(qh, ());
                        node.set_position(100, -50);
                        node.set_motion_spring(c_node::Property::Position | c_node::Property::Size, 800.0, 1.0);
                        node.set_group(Some(&group));
                        state.nodes.push(node);
                    }
                    state.nodes.push(group);
                    for seat in &state.seats {
                        let binding = seat.get_key_binding(AUDIO_MUTE, c_seat::Modifiers::empty(), qh, ());
                        binding.set_switches(
                            c_key_binding::Switches::WhenLocked | c_key_binding::Switches::NotInhibitable,
                        );
                        binding.enable();
                        seat.toggle_shortcuts_inhibitor();
                        // A hot corner of 2 x 2 at the layout's origin and
                        // one at the right edge of a 1920 wide output.
                        let regions: Vec<u8> = [0i32, 0, 2, 2, 1918, -2, 2, 2]
                            .iter()
                            .flat_map(|v| v.to_ne_bytes())
                            .collect();
                        seat.set_pointer_regions(regions);
                        // Caps Lock becomes Escape; Ctrl+H becomes BackSpace.
                        let rules: Vec<u8> = [58u32, 0, 1, 0, 35, 2, 14, 0]
                            .iter()
                            .flat_map(|v| v.to_ne_bytes())
                            .collect();
                        seat.set_key_remaps(rules);
                        state.key_bindings.push(binding);
                    }
                    manager.update_finish();
                }
                _ => {}
            }
        }

        wayland_client::event_created_child!(Wm, LimenWindowManagerV1, [
            c_manager::EVT_WINDOW_OPCODE => (LimenWindowV1, ()),
            c_manager::EVT_OUTPUT_OPCODE => (LimenOutputV1, ()),
            c_manager::EVT_SEAT_OPCODE => (LimenSeatV1, ()),
        ]);
    }

    impl Dispatch<LimenWindowV1, ()> for Wm {
        fn event(
            state: &mut Self,
            _: &LimenWindowV1,
            event: c_window::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                c_window::Event::AppId { app_id } => state.app_ids.push(app_id),
                c_window::Event::Pid { pid, uid, gid } => state.pids.push((pid, uid, gid)),
                c_window::Event::CaptureIdentifier { identifier } => state.capture_ids.push(identifier),
                c_window::Event::Dimensions { width, height, serial } => {
                    state.dimensions = Some((width, height, serial))
                }
                c_window::Event::CurrentNode {
                    x,
                    y,
                    width,
                    height,
                    scale,
                    opacity,
                    shown,
                } => state.current = Some((x, y, width, height, scale, opacity, shown)),
                c_window::Event::CurrentClip {
                    x, y, width, height, ..
                } => state.current_clip = Some((x, y, width, height)),
                _ => {}
            }
        }
    }

    impl Dispatch<LimenSeatV1, ()> for Wm {
        fn event(
            state: &mut Self,
            _: &LimenSeatV1,
            event: c_seat::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                c_seat::Event::KeyboardLocks {
                    locks: WEnum::Value(locks),
                } => state.keyboard_locks = Some(locks),
                c_seat::Event::SwitchToggled {
                    kind: WEnum::Value(kind),
                    state: WEnum::Value(switch_state),
                } => state.switches.push((kind, switch_state)),
                c_seat::Event::PointerRegion {
                    region,
                    block: WEnum::Value(block),
                } => state.pointer_region = Some((region, block)),
                _ => {}
            }
        }
    }

    impl Dispatch<LimenOutputV1, ()> for Wm {
        fn event(
            state: &mut Self,
            _: &LimenOutputV1,
            event: c_output::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let c_output::Event::Scale { scale } = event {
                state.scales.push(scale);
            }
        }
    }

    wayland_client::delegate_noop!(Wm: ignore LimenNodeV1);
    wayland_client::delegate_noop!(Wm: ignore LimenKeyBindingV1);

    #[test]
    fn one_update_reaches_the_server() {
        let (client_socket, server_socket) = UnixStream::pair().unwrap();
        let server = TestServer::start(
            Server::default(),
            |handle| {
                handle.create_global::<Server, s_manager::LimenWindowManagerV1, ()>(REVISION, ());
            },
            vec![server_socket],
        );

        let conn = Connection::from_socket(client_socket).unwrap();
        let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Wm>(&conn).unwrap();
        let qh = queue.handle();
        let mut wm = Wm::default();
        let _manager: LimenWindowManagerV1 = globals.bind(&qh, REVISION..=REVISION, ()).unwrap();

        // The first roundtrip delivers the window and update_start; the
        // second makes sure the server has processed the reply.
        queue.roundtrip(&mut wm).unwrap();
        queue.roundtrip(&mut wm).unwrap();

        assert_eq!(wm.updates, 1);
        assert_eq!(wm.windows.len(), 1);
        assert_eq!(wm.app_ids, vec![Some("foot".to_string())]);
        assert_eq!(wm.pids, vec![(4242, 1000, 100)]);
        assert_eq!(wm.capture_ids, vec!["Zq0aB7".to_owned()]);
        assert_eq!(wm.first_events.first(), Some(&"capabilities"));
        assert_eq!(wm.capabilities, Some(c_manager::Capabilities::NestedPopups));
        assert_eq!(wm.outputs.len(), 1);
        assert_eq!(wm.scales, [150]);
        assert_eq!(wm.dimensions, Some((800, 600, 0)));
        assert_eq!(wm.current, Some((40, 30, 0, 0, 1.0, 0.75, 1)));
        assert_eq!(wm.current_clip, Some((0, 0, 800, 600)));
        assert_eq!(
            wm.keyboard_locks,
            Some(c_seat::KeyboardLocks::CapsLock | c_seat::KeyboardLocks::NumLock)
        );
        assert_eq!(
            wm.switches,
            [
                (c_seat::SwitchKind::Lid, c_seat::SwitchState::On),
                (c_seat::SwitchKind::TabletMode, c_seat::SwitchState::Off)
            ]
        );
        assert_eq!(
            wm.pointer_region,
            Some((
                2,
                c_seat::PointerRegionBlock::Buttons | c_seat::PointerRegionBlock::Locked
            ))
        );

        let server = server.finish();
        assert_eq!(
            server.log,
            [
                "get_group",
                "propose_size 640x480 #1",
                "get_node",
                "set_position 100,-50",
                "spring 3 800 1",
                "set_group true",
                "get_key_binding 0x1008ff12 0",
                "set_switches 3",
                "enable",
                "toggle_shortcuts_inhibitor",
                "set_pointer_regions 0,0,2,2,1918,-2,2,2",
                "set_key_remaps 58,0,1,0,35,2,14,0",
                "update_finish"
            ]
        );
    }

    #[test]
    fn a_second_window_manager_gets_already_bound() {
        let (first_client, first_server) = UnixStream::pair().unwrap();
        let (second_client, second_server) = UnixStream::pair().unwrap();
        let server = TestServer::start(
            Server::default(),
            |handle| {
                handle.create_global::<Server, s_manager::LimenWindowManagerV1, ()>(REVISION, ());
            },
            vec![first_server, second_server],
        );

        let first = Connection::from_socket(first_client).unwrap();
        let (first_globals, mut first_queue) = wayland_client::globals::registry_queue_init::<Wm>(&first).unwrap();
        let mut first_wm = Wm::default();
        let _first_manager: LimenWindowManagerV1 = first_globals
            .bind(&first_queue.handle(), REVISION..=REVISION, ())
            .unwrap();
        first_queue.roundtrip(&mut first_wm).unwrap();

        let second = Connection::from_socket(second_client).unwrap();
        let (second_globals, mut second_queue) = wayland_client::globals::registry_queue_init::<Wm>(&second).unwrap();
        let mut second_wm = Wm::default();
        let second_manager: LimenWindowManagerV1 = second_globals
            .bind(&second_queue.handle(), REVISION..=REVISION, ())
            .unwrap();
        assert!(second_queue.roundtrip(&mut second_wm).is_err());

        let error = second
            .protocol_error()
            .expect("the second window manager got no protocol error");
        assert_eq!(error.code, s_manager::Error::AlreadyBound as u32);
        assert_eq!(error.object_id, second_manager.id().protocol_id());
        assert_eq!(error.object_interface, "limen_window_manager_v1");
        assert!(first.protocol_error().is_none());

        server.finish();
    }

    /// A window manager of an earlier revision binds version 1 (all it
    /// knows): the compositor refuses it with the revision error, whose
    /// message names both, before sending it anything else.
    #[test]
    fn a_window_manager_of_an_earlier_revision_gets_the_revision_error() {
        let (client_socket, server_socket) = UnixStream::pair().unwrap();
        let server = TestServer::start(
            Server::default(),
            |handle| {
                handle.create_global::<Server, s_manager::LimenWindowManagerV1, ()>(REVISION, ());
            },
            vec![server_socket],
        );
        let conn = Connection::from_socket(client_socket).unwrap();
        let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Wm>(&conn).unwrap();
        let mut wm = Wm::default();
        let manager: LimenWindowManagerV1 = globals.bind(&queue.handle(), 1..=1, ()).unwrap();
        assert!(queue.roundtrip(&mut wm).is_err());
        let error = conn.protocol_error().expect("no protocol error");
        assert_eq!(error.code, s_manager::Error::Revision as u32);
        assert_eq!(error.object_id, manager.id().protocol_id());
        assert!(error.message.contains("revision 6"), "{}", error.message);
        assert!(error.message.contains("version 1"), "{}", error.message);
        assert!(wm.capabilities.is_none() && wm.windows.is_empty());
        let server = server.finish();
        assert!(!server.bound, "the refused window manager took the global");
    }

    /// A compositor of an earlier revision advertises version 1: a window
    /// manager of this revision sees that in the registry and does not bind
    /// (binding at its own version would be a wl_registry error).
    #[test]
    fn a_compositor_of_an_earlier_revision_is_seen_before_binding() {
        let (client_socket, server_socket) = UnixStream::pair().unwrap();
        let server = TestServer::start(
            Server::default(),
            |handle| {
                handle.create_global::<Server, s_manager::LimenWindowManagerV1, ()>(1, ());
            },
            vec![server_socket],
        );
        let conn = Connection::from_socket(client_socket).unwrap();
        let (globals, queue) = wayland_client::globals::registry_queue_init::<Wm>(&conn).unwrap();
        let advertised = globals.contents().with_list(|list| {
            list.iter()
                .find(|g| g.interface == "limen_window_manager_v1")
                .map(|g| g.version)
        });
        assert_eq!(advertised, Some(1));
        let bound = globals.bind::<LimenWindowManagerV1, _, _>(&queue.handle(), REVISION..=REVISION, ());
        assert!(matches!(
            bound,
            Err(wayland_client::globals::BindError::UnsupportedVersion)
        ));
        let server = server.finish();
        assert!(!server.bound);
    }
}
