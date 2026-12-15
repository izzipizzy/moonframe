//! Sequential replay intervals, with nested view timings from the existing trace.
//! Keep formatting, fixture comparisons and worker timing out of each other's way.
use {
    crate::{Result, measured},
    moonframe_core::{ViewCause, ViewWork, Workspace, perf::ProviderInput},
    serde_json::Value,
    std::time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Stages {
    last: Option<Instant>,
    fields: Vec<(&'static str, &'static str, u128)>,
}

impl Stages {
    pub(crate) fn sample(record: &Value, full: bool) -> Result<Self> {
        let start = Instant::now();
        let mut stages = Self {
            fields: Vec::with_capacity(48),
            last: Some(start),
        };
        let apply = measured(record, full, &mut stages)?;
        let end = Instant::now();
        stages.at("", "verify_cleanup_ns", end)?;
        stages.fields.extend([
            ("", "apply_pair_ns", apply.as_nanos()),
            ("", "replay_ns", end.duration_since(start).as_nanos()),
        ]);
        Ok(stages)
    }

    pub(crate) fn enabled(&self) -> bool {
        self.last.is_some()
    }

    pub(crate) fn mark(&mut self, name: &'static str) -> Result<()> {
        if self.enabled() {
            self.at("", name, Instant::now())?;
        }
        Ok(())
    }

    pub(crate) fn at(
        &mut self,
        owner: &'static str,
        name: &'static str,
        end: Instant,
    ) -> Result<()> {
        if let Some(start) = self.last {
            self.last = Some(end);
            let elapsed = end
                .checked_duration_since(start)
                .ok_or("nonmonotonic inbox timer")?;
            self.fields.push((owner, name, elapsed.as_nanos()));
        }
        Ok(())
    }

    pub(crate) fn winner(
        &mut self,
        ws: &Workspace,
        owner: &'static str,
        input: ProviderInput,
        before: usize,
        drawn: usize,
        apply: Duration,
    ) -> Result<()> {
        let slot = ws.slot(owner).ok_or("missing winner")?;
        let mut trace = slot.view_history().skip(before);
        let view = trace.next().ok_or("missing winner draw")?;
        let rows = trace.next().ok_or("missing row refill")?;
        if drawn != 1
            || trace.next().is_some()
            || !matches!(&view.work, ViewWork::Draw(ViewCause::App {key, ..}) if key == owner)
            || view.source_revision != Some(input.revision)
            || rows.work != ViewWork::Draw(ViewCause::Rows)
            || rows.source_revision.is_some()
            || slot.drawn_input(owner) != Some(input)
            || !view.succeeded
            || !rows.succeeded
        {
            return Err(format!(
                "{owner} unexpected winner trace: {drawn} draws, {view:?}, {rows:?}"
            )
            .into());
        }
        let other = apply
            .checked_sub(view.elapsed + rows.elapsed)
            .ok_or("trace exceeds apply")?;
        self.fields.extend([
            (owner, "view_ns", view.elapsed.as_nanos()),
            (owner, "rows_ns", rows.elapsed.as_nanos()),
            (owner, "other_ns", other.as_nanos()),
            (owner, "draws", drawn as u128),
            (owner, "request", u128::from(input.revision.request)),
        ]);
        Ok(())
    }

    pub(crate) fn reads(&mut self, left_reads: usize, right_reads: usize) {
        if !self.enabled() {
            return;
        }
        self.fields.extend([
            ("left", "reads", left_reads as u128),
            ("right", "reads", right_reads as u128),
        ]);
    }

    pub(crate) fn header(&self) -> String {
        self.fields
            .iter()
            .map(|(owner, name, _)| {
                if owner.is_empty() {
                    name.to_string()
                } else {
                    format!("{owner}_{name}")
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    pub(crate) fn values(&self) -> String {
        self.fields
            .iter()
            .map(|(_, _, value)| value.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}
