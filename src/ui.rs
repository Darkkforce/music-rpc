//! Estado compartilhado entre o menu da bandeja e o laço que fala com o Discord.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

struct State {
    status: String,
    visible: bool,
    changed: bool,
    stopped: bool,
}

pub struct Ui {
    state: Mutex<State>,
    wake: Condvar,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            state: Mutex::new(State { status: crate::lang::tr("Iniciando...", "Starting...").into(), visible: true, changed: false, stopped: false }),
            wake: Condvar::new(),
        }
    }
}

impl Ui {
    pub fn visible(&self) -> bool {
        self.state.lock().expect("estado").visible
    }

    pub fn set_visible(&self, visible: bool) {
        let mut state = self.state.lock().expect("estado");
        state.visible = visible;
        state.changed = true;
        self.wake.notify_all();
    }

    /// Pede para o laço terminar.
    pub fn stop(&self) {
        self.state.lock().expect("estado").stopped = true;
        self.notify();
    }

    pub fn stopped(&self) -> bool {
        self.state.lock().expect("estado").stopped
    }

    /// Interrompe a espera do laço: há novidade para enviar.
    pub fn notify(&self) {
        self.state.lock().expect("estado").changed = true;
        self.wake.notify_all();
    }

    pub fn status(&self) -> String {
        self.state.lock().expect("estado").status.clone()
    }

    pub fn set_status(&self, status: &str) {
        self.state.lock().expect("estado").status = status.to_owned();
    }

    /// Espera o intervalo, ou menos se o menu ou a extensão mudarem alguma coisa.
    pub fn wait(&self, time: Duration) {
        let state = self.state.lock().expect("estado");
        let (mut state, _) = self
            .wake
            .wait_timeout_while(state, time, |s| !s.changed && !s.stopped)
            .expect("estado");
        state.changed = false;
    }
}
