mod window;

use std::error;
use winit::event_loop;

use window::app;

fn main() -> Result<(), Box<dyn error::Error>> {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"))
        .add_directive("calloop=error".parse().unwrap())
        .add_directive("gpu_allocator=warn".parse().unwrap())
        .add_directive("winit=warn".parse().unwrap());

    tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_target(false)
        .init();

    let e_l = event_loop::EventLoop::<app::UserEvent>::with_user_event().build()?;
    e_l.set_control_flow(event_loop::ControlFlow::Poll);

    let proxy = e_l.create_proxy();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut appli = app::App::new(proxy, args);
    e_l.run_app(&mut appli).map_err(Into::into)
}
