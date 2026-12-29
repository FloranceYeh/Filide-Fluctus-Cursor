use super::CURSOR_EDGE;
use anyhow::{ensure, Context, Result};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    delegate_subcompositor,
    output::{OutputHandler, OutputState},
    reexports::client::{
        globals::registry_queue_init,
        protocol::{
            wl_output::{Transform, WlOutput},
            wl_shm::Format,
            wl_subsurface::WlSubsurface,
            wl_surface::WlSurface,
        },
        Connection, EventQueue, QueueHandle,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        wlr_layer::{
            Anchor, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
    subcompositor::SubcompositorState,
};

const EDGE: i32 = CURSOR_EDGE as i32;

pub(super) struct Display {
    queue: EventQueue<State>,
    state: State,
    pool: SlotPool,
}

struct State {
    registry: RegistryState,
    outputs: OutputState,
    shm: Shm,
    screens: Vec<Screen>,
    invalidated: bool,
}

// A static transparent parent avoids rearranging Hyprland layers on every motion.
// Only the cursor-sized subsurface needs a new buffer per animation frame.
struct Screen {
    layer: LayerSurface,
    sub: WlSubsurface,
    cursor: WlSurface,
    origin: (i32, i32),
    size: (u32, u32),
    visible: bool,
}

impl Display {
    pub(super) fn connect() -> Result<Self> {
        let conn = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init(&conn)?;
        let qh = queue.handle();
        let compositor = CompositorState::bind(&globals, &qh)?;
        let subs = SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &qh)?;
        let shell = LayerShell::bind(&globals, &qh)?;
        let mut state = State {
            registry: RegistryState::new(&globals),
            outputs: OutputState::new(&globals, &qh),
            shm: Shm::bind(&globals, &qh)?,
            screens: Vec::new(),
            invalidated: false,
        };
        queue.roundtrip(&mut state)?;
        let empty = Region::new(&compositor)?;
        for output in state.outputs.outputs() {
            let origin = state
                .outputs
                .info(&output)
                .and_then(|info| info.logical_position)
                .context("missing xdg-output logical position")?;
            let parent = compositor.create_surface(&qh);
            let (sub, cursor) = subs.create_subsurface(parent.clone(), &qh);
            for surface in [&parent, &cursor] {
                surface.set_input_region(Some(empty.wl_region()));
            }
            let layer = shell.create_layer_surface(
                &qh,
                parent,
                Layer::Overlay,
                Some("fluctus-cursor"),
                Some(&output),
            );
            layer.set_anchor(Anchor::all());
            layer.set_exclusive_zone(-1);
            layer.set_size(0, 0);
            layer.commit();
            state.screens.push(Screen {
                layer,
                sub,
                cursor,
                origin,
                size: (0, 0),
                visible: false,
            });
        }
        ensure!(!state.screens.is_empty(), "no Wayland outputs");
        queue.roundtrip(&mut state)?;
        let mut pool = SlotPool::new((EDGE * EDGE * 8) as usize, &state.shm)?;
        for screen in &state.screens {
            let (w, h) = screen.size;
            ensure!(
                (1..=16384).contains(&w) && (1..=16384).contains(&h),
                "invalid layer dimensions: {w}x{h}"
            );
            let (buffer, canvas) =
                pool.create_buffer(w as i32, h as i32, w as i32 * 4, Format::Argb8888)?;
            canvas.fill(0);
            buffer.attach_to(screen.layer.wl_surface())?;
            screen.layer.commit();
        }
        Ok(Self { queue, state, pool })
    }

    pub(super) fn draw(&mut self, (x, y): (i32, i32), pixels: &[u8]) -> Result<()> {
        let mut shown = false;
        for screen in &mut self.state.screens {
            let left = x - screen.origin.0 - EDGE / 2;
            let top = y - screen.origin.1 - EDGE / 2;
            if left < screen.size.0 as i32
                && top < screen.size.1 as i32
                && left > -EDGE
                && top > -EDGE
            {
                let (buffer, canvas) =
                    self.pool
                        .create_buffer(EDGE, EDGE, EDGE * 4, Format::Argb8888)?;
                // tiny-skia premultiplied RGBA -> wl_shm native-endian ARGB.
                for (src, dst) in pixels.chunks_exact(4).zip(canvas.chunks_exact_mut(4)) {
                    dst.copy_from_slice(
                        &u32::from_be_bytes([src[3], src[0], src[1], src[2]]).to_ne_bytes(),
                    );
                }
                screen.sub.set_position(left, top);
                buffer.attach_to(&screen.cursor)?;
                screen.cursor.damage(0, 0, EDGE, EDGE);
                screen.visible = true;
                shown = true;
            } else if screen.visible {
                screen.cursor.attach(None, 0, 0);
                screen.visible = false;
            } else {
                continue;
            }
            screen.cursor.commit();
            screen.layer.commit();
        }
        ensure!(shown, "pointer outside Wayland outputs");
        self.sync()
    }

    pub(super) fn sync(&mut self) -> Result<()> {
        self.queue.roundtrip(&mut self.state)?;
        ensure!(
            !self.state.invalidated,
            "output layout changed or layer closed; restart the overlay"
        );
        Ok(())
    }
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.invalidated = true;
    }
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        c: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(screen) = self.screens.iter_mut().find(|s| &s.layer == layer) {
            if screen.size != (0, 0) && screen.size != c.new_size {
                self.invalidated = true;
            }
            screen.size = c.new_size;
        }
    }
}
impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.invalidated |= !self.screens.is_empty();
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.invalidated |= !self.screens.is_empty();
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.invalidated = true;
    }
}
impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}
impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}
impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}
delegate_compositor!(State);
delegate_subcompositor!(State);
delegate_layer!(State);
delegate_registry!(State);
delegate_output!(State);
delegate_shm!(State);
