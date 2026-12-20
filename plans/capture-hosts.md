# Capturing a selected file in two native hosts

The [GPUI test](../crates/moonframe/src/e2e/component_capture.rs) and
[Rune test](../crates/moonframe-rune/src/tests/component_capture.rs) each
click the single file in a headless window. Both run the
[real Explorer](../app/mods/explorer/main.luau) in a 320-point column with
the [same synthetic directory](../crates/moonframe-core/fixtures/component_capture.rs).
The file is data supplied to the running app. No test reconstructs the selected
state or builds a second app for replay.

1. Read the action catalog of `explorer#files`. GPUI clicks the center of
   the only `tree-row`. Rune uses the row labeled `readme.md`. Both tests
   move the pointer away and settle before capture to let hover work finish.
2. Check that `explorer.select` on `/sample/readme.md` changed from unselected
   to selected, and that the live state agrees. The catalog revision agrees with
   `component_revision` on each draw. The old revision yields
   `Stale`. The current revision without permission for `files` yields `Denied`.
3. Grant the owner and `files`, capture with the post-click revision and
   replay. Require both `matches` and direct equality with the live owner’s
   checked node tree. Settle the window again and compare the full catalog,
   state, workspace view count and native row rectangle.
4. In the final tests, arm the host's one-shot picker. Pick the same row
   through the GPUI overlay or Rune inspect command. After the click,
   take the private result and check the owner revision, replayed tree
   and selection again. This step runs outside the timing loop.

Both tests passed. Neither workspace ran an extra full view. The row stayed
at the following logical coordinates before and after capture and replay.

| Host | x | y | Width | Height |
| --- | ---: | ---: | ---: | ---: |
| GPUI | 4 | 63.5 | 312 | 24 |
| Rune | 4 | 61.5 | 312 | 24 |

The vertical origins differ by two points. These are live host measurements.
Replay checks the owner tree without laying it out in another window.
This experiment covers synthetic pointer input through native hit testing.
It does not measure OS input latency, pixel equality or display presentation.

## Reproduce

Use the debug test profile so GPUI retains its selectors. Omit
`MOONFRAME_CAPTURE_TIMINGS` for the one-shot correctness tests.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 MOONFRAME_CAPTURE_TIMINGS=1 \
  cargo test --locked -p moonframe -p moonframe-rune --lib component_capture:: \
  -- --nocapture --test-threads=1
```

## Cost of an explicit request

These samples record the **first implementation**. See the
[follow-up and final measurements](live-capture.md#measurements) for
the same tests after sharing the stylesheet.

Apple M4 Max, macOS 27.0.1, unoptimized build. After the correctness check,
each host ran three warmup iterations and recorded 30. We repeated the test
with the same binaries after observing long pauses in the first run.
Each iteration timed
idle work, then `capture_component` with the existing revision, then
`replay`. Setup, catalog lookup, test assertions, dropping the results and
logging are outside those intervals. Values are nearest-rank p50 / p95 in
microseconds.

| Host | Idle | Capture | Replay |
| --- | ---: | ---: | ---: |
| GPUI (initial) | 0.92 / 2.67 | 4,419.71 / 17,266.12 | 581.04 / 1,834.46 |
| Rune (initial) | 26.96 / 39.50 | 4,604.04 / 157,250.92 | 680.96 / 4,472.75 |
| GPUI (repeat) | 0.88 / 1.50 | 3,750.04 / 3,868.88 | 533.12 / 703.38 |
| Rune (repeat) | 17.29 / 29.71 | 3,830.46 / 3,998.50 | 497.46 / 705.33 |

GPUI drained its test executor until parked. Rune ran one housekeeping
poll with no change, and had no scheduled wake before or after the
experiment. The idle checks differ across hosts and do not estimate OS wake
frequency.

Two initial Rune captures took 285 and 157 ms. Other builds were active
on this machine, but these wall-clock samples cannot establish the cause.
Even the median capture took several milliseconds for one file. Keep
capture opt-in and outside routine frame work. These measurements give
no bound on larger inputs or release performance.

<details>
<summary>Raw samples in execution order, nanoseconds</summary>

```csv
run,host,idle_ns,capture_ns,replay_ns
Initial,GPUI,1875,3852709,785000
Initial,GPUI,2166,4086875,722625
Initial,GPUI,1041,4353291,728333
Initial,GPUI,833,4450333,680916
Initial,GPUI,791,4445833,652375
Initial,GPUI,833,4434416,594792
Initial,GPUI,750,4489834,611167
Initial,GPUI,1375,4432667,555916
Initial,GPUI,667,4216084,570625
Initial,GPUI,1208,4655916,559833
Initial,GPUI,875,4412459,574083
Initial,GPUI,917,4419709,570834
Initial,GPUI,708,4383167,563375
Initial,GPUI,1000,4417334,583584
Initial,GPUI,1000,4274500,601500
Initial,GPUI,1000,4278375,581042
Initial,GPUI,667,4423500,577417
Initial,GPUI,1250,4398000,569291
Initial,GPUI,834,4426417,569542
Initial,GPUI,875,4350542,573500
Initial,GPUI,875,4420416,563458
Initial,GPUI,1000,4394708,551166
Initial,GPUI,584,4419708,561583
Initial,GPUI,834,4257208,556250
Initial,GPUI,667,65575875,2281417
Initial,GPUI,2666,9683083,1433125
Initial,GPUI,2750,5789584,781708
Initial,GPUI,1916,4033375,690834
Initial,GPUI,1334,17266125,757542
Initial,GPUI,1459,9023834,1834458
Initial,Rune,36958,14183625,832416
Initial,Rune,39000,4317417,684125
Initial,Rune,28875,4661625,682625
Initial,Rune,26958,4286833,566042
Initial,Rune,23250,4265500,552791
Initial,Rune,20917,4267833,536542
Initial,Rune,20834,4235250,552958
Initial,Rune,20875,4468000,590208
Initial,Rune,24000,4513958,566708
Initial,Rune,22250,285295416,11828250
Initial,Rune,38917,11568542,794583
Initial,Rune,35083,12048750,1091459
Initial,Rune,37334,6497708,793875
Initial,Rune,36875,24378125,827625
Initial,Rune,37000,4803500,2403958
Initial,Rune,40167,11789959,798416
Initial,Rune,38166,5072250,811541
Initial,Rune,38875,4313125,698042
Initial,Rune,30333,4123833,627125
Initial,Rune,26958,4437167,616541
Initial,Rune,24666,4604041,624667
Initial,Rune,25291,4640500,633375
Initial,Rune,25166,4332542,587375
Initial,Rune,23167,4542666,596292
Initial,Rune,24084,4574042,593041
Initial,Rune,22584,4573167,587125
Initial,Rune,22958,157250917,4472750
Initial,Rune,39500,11890000,822000
Initial,Rune,36542,4623042,778000
Initial,Rune,31500,4659833,680958
Repeat,GPUI,1417,3627500,528709
Repeat,GPUI,459,3615042,617750
Repeat,GPUI,1292,3735125,548541
Repeat,GPUI,875,3587166,437083
Repeat,GPUI,250,3894750,681917
Repeat,GPUI,1500,3771084,533125
Repeat,GPUI,584,3807375,472875
Repeat,GPUI,500,3695667,529625
Repeat,GPUI,542,3608416,503792
Repeat,GPUI,625,3733375,587625
Repeat,GPUI,1167,3845041,528625
Repeat,GPUI,709,3840792,724375
Repeat,GPUI,2125,3868875,591083
Repeat,GPUI,1042,3852458,605375
Repeat,GPUI,1042,3828291,563917
Repeat,GPUI,875,3790334,477958
Repeat,GPUI,500,3761916,468666
Repeat,GPUI,709,3864750,645833
Repeat,GPUI,1458,3755750,629459
Repeat,GPUI,1208,3534167,465209
Repeat,GPUI,1333,3754000,498042
Repeat,GPUI,1041,3581042,406500
Repeat,GPUI,583,3744459,690792
Repeat,GPUI,1292,3750042,574083
Repeat,GPUI,708,3743625,534292
Repeat,GPUI,875,3740542,546625
Repeat,GPUI,917,3748084,471458
Repeat,GPUI,625,3726083,452750
Repeat,GPUI,750,3796209,444625
Repeat,GPUI,500,3823208,703375
Repeat,Rune,21166,3641334,435375
Repeat,Rune,6917,3998500,739166
Repeat,Rune,36000,3872125,560209
Repeat,Rune,17041,3950042,569541
Repeat,Rune,23291,3920500,532375
Repeat,Rune,20750,3807958,587208
Repeat,Rune,19042,4000250,400500
Repeat,Rune,6000,3866916,613500
Repeat,Rune,20542,3821500,517708
Repeat,Rune,17292,3838709,472584
Repeat,Rune,12959,3763291,434125
Repeat,Rune,10416,3801750,432375
Repeat,Rune,10292,3880292,485208
Repeat,Rune,21375,3715584,465709
Repeat,Rune,16750,3809000,687292
Repeat,Rune,23125,3842250,558208
Repeat,Rune,20166,3927708,543125
Repeat,Rune,14917,3697584,426334
Repeat,Rune,7125,3829167,483458
Repeat,Rune,27958,3911167,666667
Repeat,Rune,29708,3907625,678875
Repeat,Rune,27542,3919834,484125
Repeat,Rune,24459,3710542,378125
Repeat,Rune,7000,3830458,529542
Repeat,Rune,11958,3797583,497458
Repeat,Rune,10250,3786417,487667
Repeat,Rune,12709,3686959,434334
Repeat,Rune,10917,3697292,442417
Repeat,Rune,24583,3896500,705333
Repeat,Rune,26083,3913458,656500
```

</details>
