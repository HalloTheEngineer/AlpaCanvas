use crate::ai::AiSettings;
use crate::research::{configure_with_ai, ResearchMode};
use alpa_client::ResolveOptions;
use alpa_research::{
    ResearchEvent, ResearchEventSink, ResearchRequest, RunRecord, RunStore, RunSummary,
};
use async_channel::{Receiver, Sender};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug)]
pub(crate) struct StartRequest {
    pub symbol: String,
    pub mode: ResearchMode,
    pub model: Option<String>,
    pub ai: Option<AiSettings>,
    pub horizon_days: u32,
    pub max_minutes: u64,
    pub web_search: bool,
}

#[derive(Debug)]
pub(crate) enum Command {
    Start(StartRequest),
    Cancel,
    LoadRuns(String),
    LoadRun { symbol: String, run_id: String },
}

#[derive(Debug)]
pub(crate) enum WorkerEvent {
    Notice(String),
    Action(ResearchEvent),
    RunsLoaded {
        symbol: String,
        result: Result<Vec<RunSummary>, String>,
    },
    RunLoaded(Result<RunRecord, String>),
    Finished(Result<RunRecord, String>),
    Busy,
    Error(String),
}

pub(crate) struct ResearchController {
    commands: Sender<Command>,
    events: Receiver<WorkerEvent>,
}

impl ResearchController {
    pub(crate) fn spawn(options: ResolveOptions) -> Self {
        let (command_tx, command_rx) = async_channel::unbounded();
        let (event_tx, event_rx) = async_channel::unbounded();
        let thread_events = event_tx.clone();
        let spawn = std::thread::Builder::new()
            .name("alpa-research".into())
            .spawn(move || {
                let store = match RunStore::discover() {
                    Ok(store) => store,
                    Err(error) => {
                        let _ = thread_events.try_send(WorkerEvent::Error(error.to_string()));
                        return;
                    }
                };
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = thread_events.try_send(WorkerEvent::Error(format!(
                            "could not start the research runtime: {error}"
                        )));
                        return;
                    }
                };
                runtime.block_on(worker(options, store, command_rx, thread_events));
            });
        if let Err(error) = spawn {
            let _ = event_tx.try_send(WorkerEvent::Error(format!(
                "could not start the research worker: {error}"
            )));
        }
        Self {
            commands: command_tx,
            events: event_rx,
        }
    }

    pub(crate) fn command_sender(&self) -> Sender<Command> {
        self.commands.clone()
    }

    pub(crate) fn events(&self) -> Receiver<WorkerEvent> {
        self.events.clone()
    }
}

// Tab pages are recreated on close; keep the spending bound process-wide.
static GUI_RUN_ACTIVE: AtomicBool = AtomicBool::new(false);

struct RunGuard;

impl RunGuard {
    fn acquire() -> Option<Self> {
        GUI_RUN_ACTIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()?;
        Some(Self)
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        GUI_RUN_ACTIVE.store(false, Ordering::Release);
    }
}

struct ActiveRun {
    cancel: CancellationToken,
    task: JoinHandle<Result<RunRecord, String>>,
    _guard: RunGuard,
}

async fn worker(
    options: ResolveOptions,
    store: RunStore,
    commands: Receiver<Command>,
    events: Sender<WorkerEvent>,
) {
    let mut active: Option<ActiveRun> = None;
    loop {
        if active.is_none() {
            match commands.recv().await {
                Ok(Command::Start(request)) => {
                    active = start(options.clone(), store.clone(), events.clone(), request);
                    if active.is_none() {
                        let _ = events.try_send(WorkerEvent::Busy);
                    }
                }
                Ok(command) => handle_command(command, &store, &events, None),
                Err(_) => break,
            }
            continue;
        }

        enum Next {
            Command(Result<Command, async_channel::RecvError>),
            Finished(Box<Result<Result<RunRecord, String>, tokio::task::JoinError>>),
        }
        let next = {
            let current = active.as_mut().expect("active research run");
            tokio::select! {
                command = commands.recv() => Next::Command(command),
                result = &mut current.task => Next::Finished(Box::new(result)),
            }
        };
        match next {
            Next::Command(Ok(command)) => {
                let cancel = active.as_ref().map(|run| run.cancel.clone());
                handle_command(command, &store, &events, cancel);
            }
            Next::Command(Err(_)) => break,
            Next::Finished(result) => {
                active = None;
                let result = match *result {
                    Ok(result) => result,
                    Err(error) => Err(format!("research worker failed: {error}")),
                };
                let _ = events.try_send(WorkerEvent::Finished(result));
            }
        }
    }
    if let Some(mut active) = active {
        active.cancel.cancel();
        let _ = (&mut active.task).await;
    }
}

fn handle_command(
    command: Command,
    store: &RunStore,
    events: &Sender<WorkerEvent>,
    cancel: Option<CancellationToken>,
) {
    match command {
        Command::Start(_) => {
            let _ = events.try_send(WorkerEvent::Busy);
        }
        Command::Cancel => {
            if let Some(cancel) = cancel {
                cancel.cancel();
            }
        }
        Command::LoadRuns(symbol) => {
            let result = store.list_runs(&symbol).map_err(|error| error.to_string());
            let _ = events.try_send(WorkerEvent::RunsLoaded { symbol, result });
        }
        Command::LoadRun { symbol, run_id } => {
            let result = store
                .load_run(&symbol, &run_id)
                .map_err(|error| error.to_string());
            let _ = events.try_send(WorkerEvent::RunLoaded(result));
        }
    }
}

fn start(
    options: ResolveOptions,
    store: RunStore,
    events: Sender<WorkerEvent>,
    request: StartRequest,
) -> Option<ActiveRun> {
    let guard = RunGuard::acquire()?;
    let cancel = CancellationToken::new();
    let task_cancel = cancel.clone();
    let task = tokio::spawn(async move {
        let configured =
            configure_with_ai(&options, request.mode, request.model, store, request.ai)
                .map_err(|error| error.to_string())?;
        for notice in &configured.notices {
            let _ = events.try_send(WorkerEvent::Notice(notice.clone()));
        }
        let mut research_request = ResearchRequest::new(&request.symbol, configured.model);
        research_request.horizon_days = request.horizon_days;
        research_request.web_search = request.web_search;
        research_request.max_duration = Duration::from_secs(request.max_minutes.clamp(1, 30) * 60);
        let emit: ResearchEventSink = Arc::new(move |event| {
            let _ = events.try_send(WorkerEvent::Action(event));
        });
        configured
            .service
            .run(research_request, task_cancel, emit)
            .await
            .map_err(|error| error.to_string())
    });
    Some(ActiveRun {
        cancel,
        task,
        _guard: guard,
    })
}

#[cfg(test)]
mod tests {
    use super::RunGuard;

    #[test]
    fn gui_run_guard_is_exclusive_and_released() {
        let first = RunGuard::acquire().expect("first GUI run guard");
        assert!(RunGuard::acquire().is_none());
        drop(first);
        let second = RunGuard::acquire().expect("released GUI run guard");
        drop(second);
    }
}
