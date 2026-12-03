use crate::retained::BoardDriver;
use std::{fs::File, io::Write, path::Path};
use worldrunner::scene::viewer::{
    RetainedDriver, RetainedEvent, RetainedEventHost, RetainedHost, RetainedInput, RetainedTick,
};

pub(super) struct TitleTrace(File);

impl TitleTrace {
    pub(super) fn create(root: &Path) -> std::io::Result<Self> {
        File::create(root.join("title-trace.txt")).map(Self)
    }

    pub(super) fn with_driver(self, driver: &mut BoardDriver) -> TracedDriver<'_> {
        TracedDriver {
            trace: self.0,
            driver,
            remaining: TRACE_BURST,
        }
    }
}

const TRACE_BURST: u8 = 12;

pub(super) struct TracedDriver<'a> {
    trace: File,
    driver: &'a mut BoardDriver,
    remaining: u8,
}

impl RetainedDriver for TracedDriver<'_> {
    fn update(&mut self, host: &mut RetainedHost, tick: &RetainedTick) -> Result<(), String> {
        let before = host.accepted_generation();
        let result = self.driver.update(host, tick);
        let after = host.accepted_generation();
        if self.remaining > 0 || before != after || result.is_err() {
            let _ = writeln!(
                self.trace,
                "update frame={} screen={:?} size={:?} generation={before}->{after} pending={} [text, graphic, draw, native]={:?} result={result:?}",
                tick.frame,
                self.driver.screen(),
                host.size(),
                host.preparations_in_flight(),
                self.driver
                    .ui
                    .as_ref()
                    .and_then(|ui| ui.trace_draw_counts()),
            );
        }
        result
    }

    fn event(
        &mut self,
        host: &mut RetainedEventHost<'_>,
        event: &RetainedEvent,
    ) -> Result<(), String> {
        match event {
            RetainedEvent::Presented { frame } if self.remaining > 0 => {
                self.remaining -= 1;
                let stats = host.statistics().expect("presented frame statistics");
                let _ = writeln!(
                    self.trace,
                    "presented frame={frame} generation={} ui={:?}",
                    stats.generation, stats.scene.passes.ui,
                );
            }
            RetainedEvent::Input(
                input @ (RetainedInput::DisplayChanged { .. } | RetainedInput::Resized(_)),
            ) => {
                self.remaining = TRACE_BURST;
                let _ = writeln!(self.trace, "surface {input:?}");
            }
            _ => {}
        }
        self.driver.event(host, event)
    }
}
