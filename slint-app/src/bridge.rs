// the function is in th code
use crate::{
    app::{App, UserEvent},
    ui::Shell,
};
use serde_json::Value;
use std::{
    sync::{Arc, OnceLock, mpsc},
    thread,
    time::Duration,
};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::{
        run_return::EventLoopExtRunReturn,
        windows::{EventLoopBuilderExtWindows, WindowBuilderExtWindows},
    },
    window::{WindowBuilder, WindowId},
};

type Sink = Arc<dyn Fn(Value) + Send + Sync>;
static NATIVE: OnceLock<(WindowId, Sink)> = OnceLock::new();

pub fn deliver(window: WindowId, message: &str) -> bool {
    let Some((id, sink)) = NATIVE.get() else {
        return false;
    };
    if *id != window {
        return false;
    }
    if let Ok(value) = serde_json::from_str(message) {
        sink(value);
    }
    true
}

#[derive(Clone)]
pub struct Client {
    pub proxy: EventLoopProxy<UserEvent>,
    pub window: WindowId,
}
impl Client {
    pub fn send(&self, id: &str, action: &str, payload: Value) -> Result<(), String> {
        self.proxy
            .send_event(UserEvent::Ipc(
                self.window,
                serde_json::json!({"id":id,"action":action,"payload":payload}).to_string(),
            ))
            .map_err(|_| "The background service stopped. Restart the application.".into())
    }
}
pub struct Host {
    pub client: Client,
    pub app: Arc<App>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Host {
    pub fn start(vault: crate::vault::Vault, demo: bool, sink: Sink) -> Result<Self, String> {
        let (send, receive) = mpsc::sync_channel(1);
        let thread=thread::Builder::new().name("account-browser-ui".into()).spawn(move || {
            let mut builder=EventLoopBuilder::<UserEvent>::with_user_event();
            builder.with_any_thread(true);
            let mut events=builder.build();
            let proxy=events.create_proxy();
            let window=match WindowBuilder::new().with_window_classname("AccountsSlintAuxiliary").with_visible(false).with_title("Accounts background service").build(&events) {
                Ok(w)=>w,Err(e)=>{let _=send.send(Err(e.to_string()));return;}
            };
            let id=window.id();
            if NATIVE.set((id,sink.clone())).is_err() {let _=send.send(Err("The native bridge is already initialised.".into()));return;}
            let runtime=match tokio::runtime::Builder::new_multi_thread().worker_threads(2).max_blocking_threads(4).enable_all().thread_name("accounts-worker").build(){Ok(rt)=>rt,Err(e)=>{let _=send.send(Err(e.to_string()));return;}};
            let guard=runtime.enter();
            let app=App::new(vault,proxy.clone(),demo);
            let mut shell=Shell::new(app.clone(),runtime.handle().clone(),proxy.clone());
            shell.native_connect(id);
            let client=Client{proxy:proxy.clone(),window:id};
            if send.send(Ok((client,app.clone()))).is_err(){return;}
            let ticker=app.clone();
            runtime.spawn(async move {
                let mut interval=tokio::time::interval(Duration::from_secs(crate::limits::WATCH_SECS));
                loop {tokio::select!{_ = interval.tick()=>{ticker.watch();ticker.tick_backups();ticker.flush_activity();},_ = ticker.lifetime.cancelled()=>break}}
            });
            if let Err(error)=app.apply_settings(){app.log(&error,"error");}
            app.notify();
            events.run_return(|event,target,flow| {
                *flow=ControlFlow::Wait;
                match event {
                    Event::UserEvent(UserEvent::CloseWindow(wid)) if wid==id=>{*flow=ControlFlow::Exit;}
                    Event::UserEvent(UserEvent::Ipc(wid,body)) if wid==id=>shell.native_message(target,wid,&body),
                    Event::UserEvent(UserEvent::Ipc(wid,body)) if demo && shell.native_is_review(wid)=>{
                        let checked=serde_json::from_str::<Value>(&body).ok().is_some_and(|v|v["action"]=="init");
                        shell.handle(target,UserEvent::Ipc(wid,body));
                        if checked {sink(serde_json::json!({"type":"auxiliaryVerified"}));let px=proxy.clone();runtime.spawn(async move{tokio::time::sleep(Duration::from_millis(500)).await;let _=px.send_event(UserEvent::CloseWindow(wid));});}
                    }
                    Event::UserEvent(event)=>shell.handle(target,event),
                    Event::WindowEvent{window_id,event:WindowEvent::CloseRequested,..}=>shell.close_window(window_id),
                    Event::WindowEvent{window_id,event:WindowEvent::Resized(_),..}=>shell.resized(window_id),
                    _=>{}
                }
            });
            app.lifetime.cancel();
            drop(shell);drop(window);drop(guard);
            runtime.shutdown_timeout(Duration::from_secs(2));
            let _=app.save_vault();app.flush_activity();
        }).map_err(|e|e.to_string())?;
        let (client, app) = receive
            .recv_timeout(Duration::from_secs(30))
            .map_err(|e| format!("Background service could not start: {e}"))??;
        Ok(Self {
            client,
            app,
            thread: Some(thread),
        })
    }
    pub fn shutdown(&mut self) {
        self.app.lifetime.cancel();
        let _ = self
            .client
            .proxy
            .send_event(UserEvent::CloseWindow(self.client.window));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.shutdown();
    }
}
