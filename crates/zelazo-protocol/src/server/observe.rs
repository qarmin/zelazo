//! What the screen shows and how it changes over time: `tree`, `diff`, `wait`, `sample`.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde_json::json;
use zelazo_app::App;
use zelazo_test::{HarnessError, Selector, StripRecorder, TapeRecorder, TreeDump, TreeFilter};

use super::Server;
use crate::rpc::{RpcError, TIMEOUT};
use crate::schema::{
    DiffParams, DiffResult, SampleParams, SampleResult, SampleStep, TreeParams, WaitParams, WaitResult,
};

const MAX_SAMPLES: usize = 200;

impl<A: App> Server<A> {
    pub(super) fn tree(&mut self, params: TreeParams) -> Result<TreeDump, RpcError> {
        let within = match params.within {
            Some(target) => {
                let key = self.harness.resolve(Selector::from(target))?;
                let path = self
                    .harness
                    .layout()?
                    .get(&key)
                    .map(|placed| placed.path.idx().to_vec());
                Some(path.ok_or_else(|| HarnessError::NoSuchNode(format!("a layout for {key}")))?)
            }
            None => None,
        };
        let filter = TreeFilter {
            within,
            interactive: params.interactive,
            text: params.text,
            visible: params.visible,
            on_screen: params.on_screen,
        };
        let painted = self.harness.tree_painted()?;
        self.last_tree = Some(painted.clone());
        let tree = if params.paint { painted } else { painted.unpainted() };
        Ok(if filter == TreeFilter::default() {
            tree
        } else {
            tree.filtered(&filter)
        })
    }

    pub(super) fn diff(&mut self, params: DiffParams) -> Result<DiffResult, RpcError> {
        let given = match params.before {
            Some(before) => Some(serde_json::from_value::<TreeDump>(before).map_err(|error| {
                RpcError::invalid_params(format!("`before` is not a whole answer of `tree`: {error}"))
            })?),
            None => None,
        };
        let now = self.harness.tree_painted()?;
        let before = given.or_else(|| self.last_tree.take());
        let result = match before {
            Some(before) => {
                let diff = if params.paint {
                    before.diff(&now)
                } else {
                    before.unpainted().diff(&now.clone().unpainted())
                };
                DiffResult {
                    baseline: false,
                    lines: diff.lines(),
                    changes: if params.brief { Vec::new() } else { diff.changes },
                }
            }
            None => DiffResult {
                baseline: true,
                lines: Vec::new(),
                changes: Vec::new(),
            },
        };
        self.last_tree = Some(now);
        Ok(result)
    }

    pub(super) fn wait(&mut self, params: WaitParams) -> Result<WaitResult, RpcError> {
        const POLL: Duration = Duration::from_millis(5);
        let target = match (params.target, params.still) {
            (None, true) => return self.wait_still(params.advance_ms, params.timeout_ms),
            (Some(target), false) => Selector::from(target),
            _ => {
                return Err(RpcError::invalid_params(
                    "`wait` needs either `target` or `still: true`",
                ));
            }
        };
        let timeout = Duration::from_millis(params.timeout_ms.unwrap_or(5000));
        let started = Instant::now();
        let mut applied = self.harness.pump_tasks();
        loop {
            let found = match self.harness.resolve(target.clone()) {
                Ok(key) => Some(Some(key)),
                Err(HarnessError::Ambiguous { .. }) => Some(None),
                Err(HarnessError::NoSuchNode(_)) => None,
                Err(error) => return Err(error.into()),
            };
            if found.is_some() != params.gone {
                return Ok(WaitResult {
                    key: found.flatten().map(|key| key.as_str().to_owned()),
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    applied_messages: applied,
                });
            }
            if started.elapsed() >= timeout {
                let state = if params.gone {
                    "is still there"
                } else {
                    "did not appear"
                };
                return Err(
                    RpcError::new(TIMEOUT, format!("{target} {state} after {} ms", timeout.as_millis()))
                        .with_data(json!({"kind": "timeout", "applied_messages": applied})),
                );
            }
            applied += match params.advance_ms {
                Some(step) => self.harness.advance(step),
                None => {
                    std::thread::sleep(POLL);
                    self.harness.pump_tasks()
                }
            };
        }
    }

    /// Steps the application clock a frame at a time until no glide and no transition wants another frame.
    fn wait_still(&mut self, advance_ms: Option<u64>, timeout_ms: Option<u64>) -> Result<WaitResult, RpcError> {
        const FRAME_MS: u64 = 16;
        let step = advance_ms.unwrap_or(FRAME_MS).max(1);
        let limit = timeout_ms.unwrap_or(5000);
        let started = self.harness.clock().now_ms();
        let mut applied = self.harness.pump_tasks();
        loop {
            self.harness.frame()?;
            let elapsed_ms = self.harness.clock().now_ms().saturating_sub(started);
            if self.harness.next_animation_ms().is_none() {
                return Ok(WaitResult {
                    key: None,
                    elapsed_ms,
                    applied_messages: applied,
                });
            }
            if elapsed_ms >= limit {
                return Err(RpcError::new(
                    TIMEOUT,
                    format!("still moving after {limit} ms of the application clock"),
                )
                .with_data(json!({"kind": "timeout", "applied_messages": applied})));
            }
            applied += self.harness.advance(step);
        }
    }

    pub(super) fn sample(&mut self, params: SampleParams) -> Result<SampleResult, RpcError> {
        let rising = params.at_ms.windows(2).all(|pair| matches!(pair, [a, b] if a < b));
        if params.at_ms.is_empty() || params.at_ms.len() > MAX_SAMPLES || !rising {
            return Err(RpcError::invalid_params(format!(
                "`at_ms` must hold 1 to {MAX_SAMPLES} rising moments"
            )));
        }
        let within = params.within.map(Selector::from);
        let mut before = self.harness.tree_painted()?;
        let mut before_part = self.subtree(&before, within.as_ref());
        let mut seen: HashSet<String> = before_part.nodes.iter().map(|node| node.path.clone()).collect();
        let looks = (params.tape || params.strip.is_some())
            .then(|| self.harness.tape_frame())
            .transpose()?;
        let mut strip = match (&params.strip, &looks) {
            (Some(_), Some(looks)) => Some(StripRecorder::new(
                self.harness.frame()?.clone(),
                looks.clone(),
                self.harness.scale_factor(),
            )),
            _ => None,
        };
        let mut recorder = looks.map(TapeRecorder::new);
        if let Some(input) = params.input {
            self.input(input)?;
        }
        let mut now_ms = 0;
        let mut steps = Vec::with_capacity(params.at_ms.len());
        for at_ms in params.at_ms {
            self.harness.advance(at_ms - now_ms);
            now_ms = at_ms;
            let tree = self.harness.tree_painted()?;
            let part = self.subtree(&tree, within.as_ref());
            let lines = before_part.diff(&part).lines();
            before = tree;
            before_part = part;
            let animating = self.harness.next_animation_ms().is_some();
            if let Some(recorder) = recorder.as_mut() {
                let looks = self.harness.tape_frame()?;
                if let Some(strip) = strip.as_mut() {
                    let harness = &mut self.harness;
                    strip.offer(at_ms, &looks, || Ok(harness.frame()?.clone()))?;
                }
                recorder.push(at_ms, looks, animating);
                seen.extend(before_part.nodes.iter().map(|node| node.path.clone()));
            }
            let clock = self.harness.clock().now_ms();
            steps.push(SampleStep {
                at_ms,
                lines,
                animating,
                gliding: self.harness.gliding(),
                timer_in_ms: self
                    .harness
                    .runtime()
                    .next_timer_ms()
                    .map(|due| due.saturating_sub(clock)),
            });
        }
        self.last_tree = Some(before);
        let tape = recorder.map(|recorder| {
            let mut tape = recorder.finish();
            if within.is_some() {
                tape.tracks.retain(|track| seen.contains(&track.path));
            }
            tape
        });
        if let (Some(strip), Some(path), Some(tape)) = (strip, &params.strip, &tape)
            && let Some(picture) = strip.finish(tape)?
        {
            picture
                .save_png(std::path::Path::new(path))
                .map_err(HarnessError::from)?;
        }
        Ok(SampleResult {
            steps,
            tape: tape.filter(|_| params.tape),
        })
    }

    /// `tree` cut to the node `within` names and its inside; empty when that node is not in it.
    fn subtree(&mut self, tree: &TreeDump, within: Option<&Selector>) -> TreeDump {
        let Some(selector) = within else {
            return tree.clone();
        };
        let path = self
            .harness
            .resolve(selector.clone())
            .ok()
            .and_then(|key| tree.nodes.iter().find(|node| node.key == key))
            .map_or_else(|| vec![u32::MAX], |node| node.idx.clone());
        tree.clone().filtered(&TreeFilter {
            within: Some(path),
            ..TreeFilter::default()
        })
    }
}
