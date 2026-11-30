//! 50 real-world embedded control scenarios built from the Aaron block
//! library, each checked end to end:
//!
//! 1. **Model** — validates cleanly (types, feedthrough, cycles).
//! 2. **Code** — generation is deterministic, has the documented prototype,
//!    traces every block (`/* aaron:<id> */`) and uses no heap, I/O, loops,
//!    `goto` or hidden `static` state (bounded, re-entrant code).
//! 3. **Outputs** — MIL and compiled C (`-Werror`, UBSan) agree bit for bit on
//!    200 ticks of stimulus. Stateful functions run twice on two independent
//!    state instances to prove `_Init` restores a reproducible state.
//! 4. **Coverage** — together the scenarios use every block kind and every
//!    operator/mode option of the library (100%).
//!
//! Set `AARON_SCENARIOS_EXPORT=<dir>` to also write the scenarios as an Aaron
//! project (`AaronScenarios/` with a `.proj` and one `.model` per scenario)
//! that opens in the workbench via File → Open Project Folder.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use aaron_core::calibration::CalibrationSnapshot;
use aaron_core::codegen::ctypes::c_literal;
use aaron_core::codegen::p1_generator::generate_p1_bundle;
use aaron_core::interpreter::{tick_step, SimState};
use aaron_core::ir::SignalValue;
use aaron_core::schema::types::{
    Block, BlockKind as K, Connection, Model, PortDescriptor, PortDirection, ScalarType, ScalarType::*,
};
use aaron_core::validate::validate_model;
use aaron_core::ENGINE_VERSION;
use common::{c_arg, compile_and_run, find_cc, printer, render, PRELUDE};
use serde_json::{json, Value};

const TICKS: usize = 200;

// ── Model builder ────────────────────────────────────────────────────────────

/// A signal: the output port that drives it and its type.
#[derive(Clone)]
struct Sig {
    port: String,
    ty: ScalarType,
}

struct Scn {
    name: &'static str,
    purpose: &'static str,
    blocks: Vec<Block>,
    conns: Vec<Connection>,
    /// Stimulus range per Inport, in creation (= stable ID) order.
    ranges: Vec<(ScalarType, f64, f64)>,
    cal: BTreeMap<String, SignalValue>,
}

/// Input port names, matching the web editor's block specs.
fn in_names(kind: &K) -> &'static [&'static str] {
    match kind {
        K::Inport | K::Constant | K::Parameter | K::Ground => &[],
        K::Add | K::Product | K::MinMax | K::BoolAnd | K::BoolOr | K::Compare | K::BitwiseAnd
        | K::Logical | K::Bitwise => &["a", "b"],
        K::Subtract => &["minuend", "subtrahend"],
        K::Divide | K::Modulo => &["dividend", "divisor"],
        K::Switch => &["control", "true_in", "false_in"],
        K::SaturationDynamic => &["in", "lower", "upper"],
        K::Counter => &["inc", "reset"],
        K::ConditionalHold => &["in", "hold"],
        _ => &["in"],
    }
}

/// JSON parameter value `v` as type `ty`.
fn jv(ty: ScalarType, v: f64) -> Value {
    match ty {
        Bool => json!(v != 0.0),
        F32 | F64 => json!(v),
        _ if v < 0.0 => json!(v as i64),
        _ => json!(v as u64),
    }
}

impl Scn {
    fn new(name: &'static str, purpose: &'static str) -> Self {
        Scn { name, purpose, blocks: Vec::new(), conns: Vec::new(), ranges: Vec::new(), cal: BTreeMap::new() }
    }

    /// Add a block; returns its input port IDs and output signal.
    fn block(&mut self, kind: K, name: Option<&str>, in_tys: &[ScalarType], out: Option<ScalarType>, params: Value) -> (Vec<String>, Option<Sig>) {
        let id = format!("b{:03}", self.blocks.len());
        let name = name.map_or_else(|| format!("{kind:?}_{}", self.blocks.len()), str::to_string);
        let dft = !matches!(kind, K::UnitDelay | K::Delay | K::DiscreteIntegrator | K::Probe);
        let names = in_names(&kind);
        assert_eq!(names.len(), in_tys.len(), "{}: {kind:?} input count", self.name);
        let mut ports: Vec<PortDescriptor> = names.iter().zip(in_tys).map(|(n, t)| PortDescriptor {
            id: format!("{id}:{n}"), name: n.to_string(), direction: PortDirection::In, signal_type: *t, direct_feedthrough: dft,
        }).collect();
        let ins = ports.iter().map(|p| p.id.clone()).collect();
        let sig = out.map(|t| {
            ports.push(PortDescriptor {
                id: format!("{id}:out"), name: "out".into(), direction: PortDirection::Out, signal_type: t, direct_feedthrough: dft,
            });
            Sig { port: format!("{id}:out"), ty: t }
        });
        self.blocks.push(Block { id, kind, name, ports, parameters: params });
        (ins, sig)
    }

    fn wire(&mut self, from: &Sig, to: &str) {
        let id = format!("c{:03}", self.conns.len());
        self.conns.push(Connection { id, from_port: from.port.clone(), to_port: to.to_string() });
    }

    fn input(&mut self, name: &str, ty: ScalarType, lo: f64, hi: f64) -> Sig {
        self.ranges.push((ty, lo, hi));
        self.block(K::Inport, Some(name), &[], Some(ty), json!({})).1.unwrap()
    }

    fn k(&mut self, ty: ScalarType, v: f64) -> Sig {
        self.block(K::Constant, None, &[], Some(ty), json!({ "value": jv(ty, v) })).1.unwrap()
    }

    /// Tunable calibration parameter `name` with value `v` for this run.
    fn param(&mut self, name: &str, ty: ScalarType, v: f64) -> Sig {
        self.cal.insert(name.to_string(), SignalValue::from_json(&jv(ty, v), &ty).unwrap());
        self.block(K::Parameter, Some(name), &[], Some(ty), json!({ "param_id": name })).1.unwrap()
    }

    fn op(&mut self, kind: K, ins: &[&Sig], out: ScalarType, params: Value) -> Sig {
        let tys: Vec<ScalarType> = ins.iter().map(|s| s.ty).collect();
        let (ports, sig) = self.block(kind, None, &tys, Some(out), params);
        for (s, p) in ins.iter().zip(&ports) {
            self.wire(s, p);
        }
        sig.unwrap()
    }

    fn sink(&mut self, kind: K, s: &Sig) {
        let (ports, _) = self.block(kind, None, &[s.ty], None, json!({}));
        self.wire(s, &ports[0]);
    }

    /// A non-feedthrough block whose input is wired later with `wire`.
    fn feedback(&mut self, kind: K, ty: ScalarType, params: Value) -> (Sig, String) {
        let (ports, sig) = self.block(kind, None, &[ty], Some(ty), params);
        (sig.unwrap(), ports[0].clone())
    }

    fn output(&mut self, name: &str, s: &Sig) {
        let (ports, _) = self.block(K::Outport, Some(name), &[s.ty], None, json!({}));
        self.wire(s, &ports[0]);
    }

    fn model(&self) -> Model {
        Model { id: format!("scn-{}", self.name), name: self.name.into(), blocks: self.blocks.clone(), connections: self.conns.clone() }
    }
}

// ── The 50 scenarios ─────────────────────────────────────────────────────────

fn scenarios() -> Vec<Scn> {
    let mut v = Vec::new();
    let e = || json!({});

    // 1. Accelerator pedal: 12-bit ADC → percent demand.
    let mut s = Scn::new("ThrottlePedalScaling", "12-bit pedal ADC scaled to 0–100 % and clamped");
    let raw = s.input("pedal_adc", U16, 0.0, 4095.0);
    let f = s.op(K::Cast, &[&raw], F32, e());
    let pct = s.op(K::Gain, &[&f], F32, json!({ "gain": 0.02442 }));
    let y = s.op(K::Saturation, &[&pct], F32, json!({ "lower": 0.0, "upper": 100.0 }));
    s.output("pedal_pct", &y);
    v.push(s);

    // 2. BMS cell overvoltage flag.
    let mut s = Scn::new("CellOvervoltageFlag", "Cell voltage above 4.2 V raises an overvoltage flag");
    let mv = s.input("cell_mv", U16, 2500.0, 4500.0);
    let lim = s.k(U16, 4200.0);
    let y = s.op(K::Compare, &[&mv, &lim], Bool, json!({ "op": ">" }));
    s.output("overvoltage", &y);
    v.push(s);

    // 3. Fan demand limiter (signed request → unsigned duty).
    let mut s = Scn::new("FanDemandLimit", "Signed fan request clamped to 0–100 and narrowed to u8");
    let r = s.input("request_pct", I16, -200.0, 300.0);
    let c = s.op(K::Saturation, &[&r], I16, json!({ "lower": 0, "upper": 100 }));
    let y = s.op(K::Cast, &[&c], U8, e());
    s.output("fan_duty", &y);
    v.push(s);

    // 4. Motor PWM duty from a bidirectional speed command.
    let mut s = Scn::new("MotorPwmDuty", "|speed command| → PWM compare value (0–1000)");
    let cmd = s.input("speed_cmd", F32, -1.5, 1.5);
    let a = s.op(K::Abs, &[&cmd], F32, e());
    let c = s.op(K::Saturation, &[&a], F32, json!({ "lower": 0.0, "upper": 1.0 }));
    let g = s.op(K::Gain, &[&c], F32, json!({ "gain": 1000.0 }));
    let y = s.op(K::Cast, &[&g], U16, e());
    s.output("pwm_compare", &y);
    v.push(s);

    // 5. Noisy temperature sensor filter.
    let mut s = Scn::new("TemperatureFilter", "First-order low-pass on a noisy temperature sensor");
    let t = s.input("temp_raw", F32, -40.0, 125.0);
    let y = s.op(K::LowPass, &[&t], F32, json!({ "alpha": 0.2, "initial_value": 25.0 }));
    s.output("temp_filtered", &y);
    v.push(s);

    // 6. Heater thermostat with hysteresis.
    let mut s = Scn::new("HeaterThermostat", "Setpoint error → heater on/off with ±0.5 °C hysteresis");
    let t = s.input("cabin_temp", F32, 15.0, 27.0);
    let sp = s.k(F32, 21.0);
    let err = s.op(K::Subtract, &[&sp, &t], F32, e());
    let y = s.op(K::Relay, &[&err], F32, json!({ "on_point": 0.5, "off_point": -0.5, "on_value": 1.0, "off_value": 0.0, "initial_on": false }));
    s.output("heater_cmd", &y);
    v.push(s);

    // 7. Cruise control speed loop.
    let mut s = Scn::new("CruiseControlPid", "Speed error → PID throttle with output clamp and anti-windup");
    let sp = s.input("set_speed", F32, 0.0, 130.0);
    let spd = s.input("vehicle_speed", F32, 0.0, 130.0);
    let err = s.op(K::Subtract, &[&sp, &spd], F32, e());
    let y = s.op(K::Pid, &[&err], F32, json!({ "kp": 0.8, "ki": 0.05, "kd": 0.1, "lower": 0.0, "upper": 100.0 }));
    s.output("throttle_pct", &y);
    v.push(s);

    // 8. Throttle slew limit.
    let mut s = Scn::new("ThrottleRateLimit", "Throttle command slew-limited: +2 %/tick up, −5 %/tick down");
    let c = s.input("throttle_req", F32, 0.0, 100.0);
    let y = s.op(K::RateLimiter, &[&c], F32, json!({ "rising": 2.0, "falling": -5.0, "initial_value": 0.0 }));
    s.output("throttle_cmd", &y);
    v.push(s);

    // 9. Digital input debounce.
    let mut s = Scn::new("SwitchDebounce", "Switch input accepted after 5 consecutive high samples");
    let raw = s.input("switch_raw", Bool, 0.0, 1.0);
    let low = s.op(K::BoolNot, &[&raw], Bool, e());
    let n = s.op(K::Counter, &[&raw, &low], U8, json!({ "limit": 5, "initial_value": 0, "on_limit": "saturate" }));
    let five = s.k(U8, 5.0);
    let y = s.op(K::Compare, &[&n, &five], Bool, json!({ "op": ">=" }));
    s.output("switch_stable", &y);
    v.push(s);

    // 10. Button press counter (rising edges, wraps 0–9).
    let mut s = Scn::new("ButtonPressCounter", "Rising-edge press counter wrapping 0–9 with a reset input");
    let b = s.input("button", Bool, 0.0, 1.0);
    let rst = s.input("reset", Bool, 0.0, 1.0);
    let edge = s.op(K::Detect, &[&b], Bool, json!({ "mode": "increase", "initial_value": false }));
    let y = s.op(K::Counter, &[&edge, &rst], U8, json!({ "limit": 9, "initial_value": 0, "on_limit": "wrap" }));
    s.output("press_count", &y);
    v.push(s);

    // 11. Wheel speed from encoder pulses.
    let mut s = Scn::new("WheelSpeedFromPulses", "Pulses per window / window length → speed (incl. dt = 0)");
    let p = s.input("pulses", U16, 0.0, 500.0);
    let dt = s.input("window_ms", U16, 0.0, 20.0);
    let pf = s.op(K::Cast, &[&p], F32, e());
    let df = s.op(K::Cast, &[&dt], F32, e());
    let q = s.op(K::Divide, &[&pf, &df], F32, e());
    let y = s.op(K::Gain, &[&q], F32, json!({ "gain": 3.6 }));
    s.output("wheel_speed", &y);
    v.push(s);

    // 12. Active-low lamp driver port.
    let mut s = Scn::new("ActiveLowLampDrive", "Lamp command AND enable mask, inverted for an active-low port");
    let cmd = s.input("lamp_cmd", U8, 0.0, 255.0);
    let en = s.input("lamp_enable", U8, 0.0, 255.0);
    let y = s.op(K::Bitwise, &[&cmd, &en], U8, json!({ "op": "nand" }));
    s.output("port_out", &y);
    v.push(s);

    // 13. Redundant sensor plausibility.
    let mut s = Scn::new("RedundantSensorCheck", "Two sensors must agree within 2 units, else fault");
    let a = s.input("sensor_a", F32, 0.0, 100.0);
    let b = s.input("sensor_b", F32, 0.0, 100.0);
    let d = s.op(K::Subtract, &[&a, &b], F32, e());
    let ad = s.op(K::Abs, &[&d], F32, e());
    let ok = s.op(K::Interval, &[&ad], Bool, json!({ "lower": 0.0, "upper": 2.0, "lower_closed": true, "upper_closed": false }));
    let y = s.op(K::BoolNot, &[&ok], Bool, e());
    s.output("plausibility_fault", &y);
    v.push(s);

    // 14. Power window anti-pinch (calibratable threshold).
    let mut s = Scn::new("WindowAntiPinch", "Motor current above a calibrated limit near closing → reverse");
    let i = s.input("motor_current_ma", U16, 0.0, 8000.0);
    let pos = s.input("window_pos_pct", U8, 0.0, 100.0);
    let lim = s.param("pinch_current_ma", U16, 5000.0);
    let hi = s.op(K::Compare, &[&i, &lim], Bool, json!({ "op": ">" }));
    let top = s.k(U8, 95.0);
    let closing = s.op(K::Compare, &[&pos, &top], Bool, json!({ "op": "<" }));
    let y = s.op(K::BoolAnd, &[&hi, &closing], Bool, e());
    s.output("reverse_request", &y);
    v.push(s);

    // 15. Turn indicator flasher.
    let mut s = Scn::new("TurnSignalFlasher", "10-tick flash period (5 on / 5 off) while enabled");
    let en = s.input("indicator_on", Bool, 0.0, 1.0);
    let off = s.op(K::BoolNot, &[&en], Bool, e());
    let ph = s.op(K::Counter, &[&en, &off], U8, json!({ "limit": 9, "initial_value": 0, "on_limit": "wrap" }));
    let half = s.k(U8, 5.0);
    let lit = s.op(K::Compare, &[&ph, &half], Bool, json!({ "op": "<" }));
    let y = s.op(K::BoolAnd, &[&lit, &en], Bool, e());
    s.output("lamp", &y);
    v.push(s);

    // 16. Door open while moving (3-tick confirmation).
    let mut s = Scn::new("DoorOpenWhileMoving", "Door open and speed > 5 for this and 3 ticks earlier → warning");
    let door = s.input("door_open", Bool, 0.0, 1.0);
    let spd = s.input("speed_kph", F32, 0.0, 30.0);
    let five = s.k(F32, 5.0);
    let mov = s.op(K::Compare, &[&spd, &five], Bool, json!({ "op": ">" }));
    let now = s.op(K::BoolAnd, &[&door, &mov], Bool, e());
    let before = s.op(K::Delay, &[&now], Bool, json!({ "length": 3, "initial_value": false }));
    let y = s.op(K::Logical, &[&now, &before], Bool, json!({ "op": "and" }));
    s.output("door_warning", &y);
    v.push(s);

    // 17. Gear selection from a speed table.
    let mut s = Scn::new("GearSelectionTable", "Vehicle speed → gear via interpolated shift table, floored");
    let spd = s.input("speed_kph", F32, 0.0, 200.0);
    let g = s.op(K::Lookup1d, &[&spd], F32, json!({ "breakpoints": [0.0, 20.0, 40.0, 70.0, 100.0], "table": [1.0, 2.0, 3.0, 4.0, 5.0] }));
    let fl = s.op(K::Rounding, &[&g], F32, json!({ "op": "floor" }));
    let y = s.op(K::Cast, &[&fl], U8, e());
    s.output("gear", &y);
    v.push(s);

    // 18. NTC thermistor linearisation.
    let mut s = Scn::new("ThermistorLinearization", "NTC ADC counts → °C through a calibration table");
    let adc = s.input("ntc_adc", U16, 0.0, 4095.0);
    let f = s.op(K::Cast, &[&adc], F32, e());
    let y = s.op(K::Lookup1d, &[&f], F32, json!({ "breakpoints": [0.0, 500.0, 1500.0, 2500.0, 3500.0, 4095.0], "table": [150.0, 100.0, 60.0, 25.0, -10.0, -40.0] }));
    s.output("temp_c", &y);
    v.push(s);

    // 19. Tank level from net flow.
    let mut s = Scn::new("TankLevelIntegrator", "Net flow integrated into a 0–100 % tank level");
    let qi = s.input("inflow", F32, 0.0, 5.0);
    let qo = s.input("outflow", F32, 0.0, 5.0);
    let net = s.op(K::Subtract, &[&qi, &qo], F32, e());
    let y = s.op(K::DiscreteIntegrator, &[&net], F32, json!({ "gain": 0.5, "lower": 0.0, "upper": 100.0, "initial_value": 50.0 }));
    s.output("tank_level", &y);
    v.push(s);

    // 20. Trip odometer.
    let mut s = Scn::new("TripOdometer", "Speed (km/h) integrated to whole metres travelled");
    let spd = s.input("speed_kph", U16, 0.0, 250.0);
    let f = s.op(K::Cast, &[&spd], F64, e());
    let mps = s.op(K::Gain, &[&f], F64, json!({ "gain": 0.2777777777777778 }));
    let m = s.op(K::DiscreteIntegrator, &[&mps], F64, json!({ "gain": 1.0, "lower": 0.0, "upper": 1e9, "initial_value": 0.0 }));
    let y = s.op(K::Rounding, &[&m], F64, json!({ "op": "fix" }));
    s.output("trip_m", &y);
    v.push(s);

    // 21. Status word packing.
    let mut s = Scn::new("StatusWordPacking", "OK/WARN/ERR flags packed into bits 0–2 of a status byte");
    let ok = s.input("ok", Bool, 0.0, 1.0);
    let warn = s.input("warn", Bool, 0.0, 1.0);
    let err = s.input("err", Bool, 0.0, 1.0);
    let zero = s.block(K::Ground, None, &[], Some(U8), e()).1.unwrap();
    let (b0, b1, b2) = (s.k(U8, 1.0), s.k(U8, 2.0), s.k(U8, 4.0));
    let x0 = s.op(K::Switch, &[&ok, &b0, &zero], U8, e());
    let x1 = s.op(K::Switch, &[&warn, &b1, &zero], U8, e());
    let x2 = s.op(K::Switch, &[&err, &b2, &zero], U8, e());
    let o1 = s.op(K::Bitwise, &[&x0, &x1], U8, json!({ "op": "or" }));
    let y = s.op(K::Bitwise, &[&o1, &x2], U8, json!({ "op": "or" }));
    s.output("status_word", &y);
    v.push(s);

    // 22. Status bit test.
    let mut s = Scn::new("StatusBitClear", "True when bit 4 of the status byte is clear (NOR mask)");
    let st = s.input("status", U8, 0.0, 255.0);
    let mask = s.k(U8, 239.0); // 0xEF: every bit except 4
    let n = s.op(K::Bitwise, &[&st, &mask], U8, json!({ "op": "nor" }));
    let z = s.k(U8, 0.0);
    let y = s.op(K::Compare, &[&n, &z], Bool, json!({ "op": "!=" }));
    s.output("bit4_clear", &y);
    v.push(s);

    // 23. CAN signal extraction.
    let mut s = Scn::new("CanSignalExtraction", "Byte 1 of a 32-bit CAN payload word");
    let w = s.input("can_word", U32, 0.0, 4294967295.0);
    let sh = s.op(K::Shift, &[&w], U32, json!({ "direction": "right", "count": 8 }));
    let ff = s.k(U32, 255.0);
    let m = s.op(K::BitwiseAnd, &[&sh, &ff], U32, e());
    let y = s.op(K::Cast, &[&m], U8, e());
    s.output("byte1", &y);
    v.push(s);

    // 24. CAN word packing.
    let mut s = Scn::new("CanWordPacking", "Two bytes packed big-endian into a 16-bit word");
    let hi = s.input("hi", U8, 0.0, 255.0);
    let lo = s.input("lo", U8, 0.0, 255.0);
    let h = s.op(K::Cast, &[&hi], U16, e());
    let l = s.op(K::Cast, &[&lo], U16, e());
    let hs = s.op(K::Shift, &[&h], U16, json!({ "direction": "left", "count": 8 }));
    let y = s.op(K::Bitwise, &[&hs, &l], U16, json!({ "op": "or" }));
    s.output("word", &y);
    v.push(s);

    // 25. Diagnostic fault masking.
    let mut s = Scn::new("FaultMasking", "Active faults with suppressed ones masked out (f & ~mask)");
    let f = s.input("active_faults", U16, 0.0, 65535.0);
    let m = s.input("suppress_mask", U16, 0.0, 65535.0);
    let nm = s.op(K::BitNot, &[&m], U16, e());
    let y = s.op(K::Bitwise, &[&f, &nm], U16, json!({ "op": "and" }));
    s.output("reported_faults", &y);
    v.push(s);

    // 26. Nibble checksum.
    let mut s = Scn::new("NibbleChecksum", "XOR of the two nibbles of a byte (4-bit checksum)");
    let b = s.input("data", U8, 0.0, 255.0);
    let hi = s.op(K::Shift, &[&b], U8, json!({ "direction": "right", "count": 4 }));
    let x = s.op(K::Bitwise, &[&b, &hi], U8, json!({ "op": "xor" }));
    let m = s.k(U8, 15.0);
    let y = s.op(K::Bitwise, &[&x, &m], U8, json!({ "op": "and" }));
    s.output("checksum", &y);
    v.push(s);

    // 27. Alive-counter timeout (E2E protection).
    let mut s = Scn::new("AliveCounterTimeout", "Rolling counter frozen for 3+ ticks → communication timeout");
    let ac = s.input("alive_counter", U8, 0.0, 15.0);
    let chg = s.op(K::Detect, &[&ac], Bool, json!({ "mode": "change", "initial_value": 0 }));
    let same = s.op(K::BoolNot, &[&chg], Bool, e());
    let n = s.op(K::Counter, &[&same, &chg], U8, json!({ "limit": 10, "initial_value": 0, "on_limit": "saturate" }));
    let three = s.k(U8, 3.0);
    let y = s.op(K::Compare, &[&n, &three], Bool, json!({ "op": ">=" }));
    s.output("timeout", &y);
    v.push(s);

    // 28. Fuel drop detector.
    let mut s = Scn::new("FuelDropDetector", "Fuel level lower than last sample");
    let f = s.input("fuel_l", F32, 0.0, 60.0);
    let y = s.op(K::Detect, &[&f], Bool, json!({ "mode": "decrease", "initial_value": 0.0 }));
    s.output("fuel_dropping", &y);
    v.push(s);

    // 29. Front/rear torque split.
    let mut s = Scn::new("TorqueSplit", "Total torque × front ratio → front axle torque");
    let t = s.input("total_torque", F32, -300.0, 300.0);
    let r = s.input("front_ratio", F32, 0.0, 1.0);
    let y = s.op(K::Product, &[&t, &r], F32, e());
    s.output("front_torque", &y);
    v.push(s);

    // 30. Integer electrical power.
    let mut s = Scn::new("ElectricalPowerInt", "mV × mA / 1000 → mW in saturating 32-bit integer math");
    let u = s.input("voltage_mv", I32, 0.0, 60000.0);
    let i = s.input("current_ma", I32, -60000.0, 60000.0);
    let p = s.op(K::Product, &[&u, &i], I32, e());
    let k = s.k(I32, 1000.0);
    let y = s.op(K::Divide, &[&p, &k], I32, e());
    s.output("power_mw", &y);
    v.push(s);

    // 31. Angle wrap.
    let mut s = Scn::new("AngleWrap360", "Signed angle wrapped to [0, 360) degrees");
    let a = s.input("angle_deg", I16, -720.0, 720.0);
    let k = s.k(I16, 360.0);
    let y = s.op(K::Modulo, &[&a, &k], I16, json!({ "op": "mod" }));
    s.output("angle_wrapped", &y);
    v.push(s);

    // 32. Task rate divider.
    let mut s = Scn::new("TaskRateDivider", "Base tick counter → 1-in-10 slow task release flag");
    let t = s.input("tick", U32, 0.0, 1000000.0);
    let ten = s.k(U32, 10.0);
    let r = s.op(K::Modulo, &[&t, &ten], U32, json!({ "op": "rem" }));
    let z = s.k(U32, 0.0);
    let y = s.op(K::Compare, &[&r, &z], Bool, json!({ "op": "==" }));
    s.output("slow_task", &y);
    v.push(s);

    // 33. Steering deadband.
    let mut s = Scn::new("SteeringDeadband", "Steering torque deadband ±0.5 then scaled assist");
    let st = s.input("steer_torque", F32, -10.0, 10.0);
    let dz = s.op(K::DeadZone, &[&st], F32, json!({ "start": -0.5, "end": 0.5 }));
    let y = s.op(K::Gain, &[&dz], F32, json!({ "gain": 0.1 }));
    s.output("assist", &y);
    v.push(s);

    // 34. Joystick dead zone (integer).
    let mut s = Scn::new("JoystickDeadzone", "10-bit joystick with a ±50 count dead zone");
    let j = s.input("joystick", I16, -512.0, 512.0);
    let y = s.op(K::DeadZone, &[&j], I16, json!({ "start": -50, "end": 50 }));
    s.output("joystick_cmd", &y);
    v.push(s);

    // 35. Dynamic current limit.
    let mut s = Scn::new("DynamicCurrentLimit", "Current demand clamped to runtime limits from the BMS");
    let d = s.input("current_demand", F32, -50.0, 250.0);
    let lo = s.input("regen_limit", F32, -20.0, 0.0);
    let hi = s.input("discharge_limit", F32, 50.0, 200.0);
    let y = s.op(K::SaturationDynamic, &[&d, &lo, &hi], F32, e());
    s.output("current_cmd", &y);
    v.push(s);

    // 36. Hottest of three coolant sensors.
    let mut s = Scn::new("MaxCoolantTemp", "Maximum of three coolant temperature sensors");
    let t1 = s.input("t1", I16, -40.0, 150.0);
    let t2 = s.input("t2", I16, -40.0, 150.0);
    let t3 = s.input("t3", I16, -40.0, 150.0);
    let m = s.op(K::MinMax, &[&t1, &t2], I16, json!({ "op": "max" }));
    let y = s.op(K::MinMax, &[&m, &t3], I16, json!({ "op": "max" }));
    s.output("t_max", &y);
    v.push(s);

    // 37. Weakest battery cell.
    let mut s = Scn::new("MinCellVoltage", "Minimum of two cell voltages");
    let a = s.input("cell1_mv", U16, 2800.0, 4200.0);
    let b = s.input("cell2_mv", U16, 2800.0, 4200.0);
    let y = s.op(K::MinMax, &[&a, &b], U16, json!({ "op": "min" }));
    s.output("cell_min_mv", &y);
    v.push(s);

    // 38. Motor direction.
    let mut s = Scn::new("MotorDirection", "Signed speed → direction −1 / 0 / +1");
    let sp = s.input("motor_speed", F32, -50.0, 50.0);
    let sg = s.op(K::Sign, &[&sp], F32, e());
    let y = s.op(K::Cast, &[&sg], I8, e());
    s.output("direction", &y);
    v.push(s);

    // 39. Regenerative braking torque.
    let mut s = Scn::new("RegenTorqueCommand", "Negative drive torque → positive regen torque, limited to 150");
    let t = s.input("drive_torque", F32, -200.0, 200.0);
    let n = s.op(K::UnaryMinus, &[&t], F32, e());
    let y = s.op(K::Saturation, &[&n], F32, json!({ "lower": 0.0, "upper": 150.0 }));
    s.output("regen_torque", &y);
    v.push(s);

    // 40. Seatbelt reminder.
    let mut s = Scn::new("SeatbeltReminder", "Ignition on, belt unbuckled and speed > 10 → chime");
    let belt = s.input("belt_buckled", Bool, 0.0, 1.0);
    let ign = s.input("ignition", Bool, 0.0, 1.0);
    let spd = s.input("speed_kph", U8, 0.0, 120.0);
    let ign_off = s.op(K::BoolNot, &[&ign], Bool, e());
    let unbelted = s.op(K::Logical, &[&belt, &ign_off], Bool, json!({ "op": "nor" }));
    let mov = s.op(K::Interval, &[&spd], Bool, json!({ "lower": 10, "upper": 255, "lower_closed": false, "upper_closed": true }));
    let y = s.op(K::Logical, &[&unbelted, &mov], Bool, json!({ "op": "and" }));
    s.output("chime", &y);
    v.push(s);

    // 41. Two-hand control fault.
    let mut s = Scn::new("TwoHandControlFault", "Only one hand pressed for 10+ ticks → fault (press safety)");
    let l = s.input("left_button", Bool, 0.0, 1.0);
    let r = s.input("right_button", Bool, 0.0, 1.0);
    let one = s.op(K::Logical, &[&l, &r], Bool, json!({ "op": "xor" }));
    let ok = s.op(K::BoolNot, &[&one], Bool, e());
    let n = s.op(K::Counter, &[&one, &ok], U8, json!({ "limit": 20, "initial_value": 0, "on_limit": "saturate" }));
    let ten = s.k(U8, 10.0);
    let y = s.op(K::Compare, &[&n, &ten], Bool, json!({ "op": ">=" }));
    s.output("two_hand_fault", &y);
    v.push(s);

    // 42. Complementary switch check.
    let mut s = Scn::new("ComplementarySwitchCheck", "NO/NC contact pair must disagree; equal → fault");
    let no = s.input("contact_no", Bool, 0.0, 1.0);
    let nc = s.input("contact_nc", Bool, 0.0, 1.0);
    let y = s.op(K::Logical, &[&no, &nc], Bool, json!({ "op": "xnor" }));
    s.output("contact_fault", &y);
    v.push(s);

    // 43. Machine safety interlock.
    let mut s = Scn::new("SafetyInterlock", "Stop unless door and guard are closed, or on E-stop");
    let door = s.input("door_closed", Bool, 0.0, 1.0);
    let guard = s.input("guard_closed", Bool, 0.0, 1.0);
    let estop = s.input("estop", Bool, 0.0, 1.0);
    let open = s.op(K::Logical, &[&door, &guard], Bool, json!({ "op": "nand" }));
    let y = s.op(K::Logical, &[&open, &estop], Bool, json!({ "op": "or" }));
    s.output("stop", &y);
    v.push(s);

    // 44. ADC sample-and-hold.
    let mut s = Scn::new("AdcSampleHold", "ADC value captured on sample strobe, held otherwise");
    let adc = s.input("adc_v", F32, 0.0, 3.3);
    let smp = s.input("sample", Bool, 0.0, 1.0);
    let hold = s.op(K::BoolNot, &[&smp], Bool, e());
    let y = s.op(K::ConditionalHold, &[&adc, &hold], F32, json!({ "initial_value": 0.0 }));
    s.output("adc_held", &y);
    v.push(s);

    // 45. Last valid value with observation points.
    let mut s = Scn::new("LastValidValue", "Keep the last valid sensor value; probe raw, terminate unused diag");
    let val = s.input("sensor_value", I16, -1000.0, 1000.0);
    let valid = s.input("valid", Bool, 0.0, 1.0);
    let diag = s.input("diag_code", U8, 0.0, 255.0);
    s.sink(K::Probe, &val);
    s.sink(K::Terminator, &diag);
    let inv = s.op(K::BoolNot, &[&valid], Bool, e());
    let y = s.op(K::ConditionalHold, &[&val, &inv], I16, json!({ "initial_value": 0 }));
    s.output("value_out", &y);
    v.push(s);

    // 46. 4-sample moving average.
    let mut s = Scn::new("MovingAverage4", "Mean of the last four samples (Unit Delay + Delay taps)");
    let x = s.input("x", F32, -10.0, 10.0);
    let z1 = s.op(K::UnitDelay, &[&x], F32, json!({ "initial_value": 0.0 }));
    let z2 = s.op(K::Delay, &[&x], F32, json!({ "length": 2, "initial_value": 0.0 }));
    let z3 = s.op(K::Delay, &[&x], F32, json!({ "length": 3, "initial_value": 0.0 }));
    let a1 = s.op(K::Add, &[&x, &z1], F32, e());
    let a2 = s.op(K::Add, &[&a1, &z2], F32, e());
    let a3 = s.op(K::Add, &[&a2, &z3], F32, e());
    let y = s.op(K::Gain, &[&a3], F32, json!({ "gain": 0.25 }));
    s.output("x_avg", &y);
    v.push(s);

    // 47. First-order lag built from primitives with a feedback loop.
    let mut s = Scn::new("FirstOrderLagFeedback", "y += 0.1·(u − y) with an explicit Unit Delay feedback loop");
    let u = s.input("u", F32, 0.0, 100.0);
    let (yp, yp_in) = s.feedback(K::UnitDelay, F32, json!({ "initial_value": 0.0 }));
    let d = s.op(K::Subtract, &[&u, &yp], F32, e());
    let g = s.op(K::Gain, &[&d], F32, json!({ "gain": 0.1 }));
    let y = s.op(K::Add, &[&yp, &g], F32, e());
    s.wire(&y, &yp_in);
    s.output("y", &y);
    v.push(s);

    // 48. EV charge time estimate.
    let mut s = Scn::new("ChargeTimeEstimate", "Remaining energy / charge power → whole minutes (rounded up)");
    let kwh = s.input("remaining_kwh", F32, 0.0, 80.0);
    let kw = s.input("charge_kw", F32, 1.0, 22.0);
    let h = s.op(K::Divide, &[&kwh, &kw], F32, e());
    let m = s.op(K::Gain, &[&h], F32, json!({ "gain": 60.0 }));
    let c = s.op(K::Rounding, &[&m], F32, json!({ "op": "ceil" }));
    let y = s.op(K::Cast, &[&c], U16, e());
    s.output("minutes_left", &y);
    v.push(s);

    // 49. 8-bit PWM compare value.
    let mut s = Scn::new("PwmCompareValue", "Duty 0–1 → nearest 8-bit timer compare value");
    let d = s.input("duty", F32, 0.0, 1.0);
    let g = s.op(K::Gain, &[&d], F32, json!({ "gain": 255.0 }));
    let r = s.op(K::Rounding, &[&g], F32, json!({ "op": "round" }));
    let y = s.op(K::Cast, &[&r], U8, e());
    s.output("ocr", &y);
    v.push(s);

    // 50. Low-fuel warning (calibratable threshold).
    let mut s = Scn::new("LowFuelWarning", "Below the calibrated threshold, or at/under 5 % → warning lamp");
    let f = s.input("fuel_pct", U8, 0.0, 100.0);
    let thr = s.param("low_fuel_pct", U8, 15.0);
    let low = s.op(K::Compare, &[&f, &thr], Bool, json!({ "op": "<" }));
    let five = s.k(U8, 5.0);
    let crit = s.op(K::Compare, &[&f, &five], Bool, json!({ "op": "<=" }));
    let y = s.op(K::BoolOr, &[&low, &crit], Bool, e());
    s.output("low_fuel_lamp", &y);
    v.push(s);

    v
}

// ── Coverage ─────────────────────────────────────────────────────────────────

/// Every block kind. `exhaustive` fails to compile when a kind is added
/// without updating this list.
const ALL_KINDS: [K; 44] = [
    K::Inport, K::Outport, K::Constant, K::Parameter, K::Add, K::Subtract, K::Saturation, K::Cast,
    K::BoolAnd, K::BoolOr, K::BoolNot, K::Compare, K::Switch, K::BitwiseAnd, K::UnitDelay, K::Probe,
    K::Ground, K::Terminator, K::Product, K::Divide, K::Gain, K::UnaryMinus, K::Abs, K::Sign, K::MinMax,
    K::DeadZone, K::Modulo, K::SaturationDynamic, K::Rounding, K::Logical, K::Bitwise, K::BitNot, K::Shift,
    K::Interval, K::Delay, K::Detect, K::Counter, K::Relay, K::RateLimiter, K::DiscreteIntegrator, K::LowPass,
    K::ConditionalHold, K::Pid, K::Lookup1d,
];

#[allow(dead_code)]
fn exhaustive(k: K) {
    match k {
        K::Inport | K::Outport | K::Constant | K::Parameter | K::Add | K::Subtract | K::Saturation | K::Cast
        | K::BoolAnd | K::BoolOr | K::BoolNot | K::Compare | K::Switch | K::BitwiseAnd | K::UnitDelay | K::Probe
        | K::Ground | K::Terminator | K::Product | K::Divide | K::Gain | K::UnaryMinus | K::Abs | K::Sign | K::MinMax
        | K::DeadZone | K::Modulo | K::SaturationDynamic | K::Rounding | K::Logical | K::Bitwise | K::BitNot | K::Shift
        | K::Interval | K::Delay | K::Detect | K::Counter | K::Relay | K::RateLimiter | K::DiscreteIntegrator | K::LowPass
        | K::ConditionalHold | K::Pid | K::Lookup1d => {}
    }
}

/// Every operator/mode a library block offers, as `Kind.key=value`.
fn all_options() -> BTreeSet<String> {
    let table: &[(K, &str, &[&str])] = &[
        (K::Compare, "op", &["<", "<=", "==", "!=", ">=", ">"]),
        (K::Logical, "op", &["and", "or", "xor", "nand", "nor", "xnor"]),
        (K::Bitwise, "op", &["and", "or", "xor", "nand", "nor"]),
        (K::Rounding, "op", &["floor", "ceil", "round", "fix"]),
        (K::MinMax, "op", &["min", "max"]),
        (K::Modulo, "op", &["rem", "mod"]),
        (K::Detect, "mode", &["change", "increase", "decrease"]),
        (K::Shift, "direction", &["left", "right"]),
        (K::Counter, "on_limit", &["wrap", "saturate"]),
        (K::Interval, "lower_closed", &["true", "false"]),
        (K::Interval, "upper_closed", &["true", "false"]),
        (K::Relay, "initial_on", &["false"]),
    ];
    table.iter().flat_map(|(k, key, vals)| vals.iter().map(move |v| format!("{k:?}.{key}={v}"))).collect()
}

fn used_options(b: &Block) -> Vec<String> {
    ["op", "mode", "direction", "on_limit", "lower_closed", "upper_closed", "initial_on"]
        .iter()
        .filter_map(|key| b.parameters.get(*key).map(|v| {
            let v = v.as_str().map_or_else(|| v.to_string(), str::to_string);
            format!("{:?}.{key}={v}", b.kind)
        }))
        .collect()
}

// ── Stimulus ─────────────────────────────────────────────────────────────────

/// Deterministic per-scenario stimulus: tick 0 at the low end, tick 1 at the
/// high end, then a random walk with holds (exercises state/edge logic) and
/// occasional jumps (exercises limits).
fn stimulus(scn: &Scn) -> Vec<Vec<SignalValue>> {
    let mut seed = scn.name.bytes().fold(0x9E37_79B9_7F4A_7C15u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
    let mut rnd = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut frac: Vec<f64> = vec![0.5; scn.ranges.len()];
    (0..TICKS)
        .map(|t| {
            scn.ranges.iter().enumerate().map(|(i, &(ty, lo, hi))| {
                frac[i] = match t {
                    0 => 0.0,
                    1 => 1.0,
                    _ if ty == Bool => if rnd() < 0.25 { 1.0 - frac[i].round() } else { frac[i].round() },
                    _ => {
                        let r = rnd();
                        if r < 0.08 { rnd() } else if r < 0.3 { frac[i] } else { (frac[i] + (rnd() - 0.5) * 0.2).clamp(0.0, 1.0) }
                    }
                };
                let x = lo + frac[i] * (hi - lo);
                let x = if ty.is_float() || ty == Bool { x } else { x.round() };
                SignalValue::from_json(&jv(ty, x), &ty).unwrap()
            }).collect()
        })
        .collect()
}

// ── Code checks ──────────────────────────────────────────────────────────────

fn strip_comments(c: &str) -> String {
    let mut out = String::new();
    let mut rest = c;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = rest[i..].find("*/").map_or("", |j| &rest[i + j + 2..]);
    }
    out + rest
}

/// Embedded coding rules every generated function must satisfy.
fn check_code(scn: &Scn, m: &Model, header: &str, source: &str, stateful: bool) {
    let code = strip_comments(&format!("{header}\n{source}"));
    for (pat, rule) in [
        ("malloc", "no dynamic memory"), ("calloc", "no dynamic memory"), ("realloc", "no dynamic memory"),
        ("free(", "no dynamic memory"), ("stdio", "no I/O"), ("printf", "no I/O"), ("goto", "no goto"),
        ("while", "no unbounded loops"), ("for (", "no loops (bounded straight-line code)"),
        ("static ", "no hidden static state (re-entrant)"), ("extern ", "no external globals"),
    ] {
        assert!(!code.contains(pat), "{}: generated C violates '{rule}' ({pat:?})", scn.name);
    }
    let f = scn.name;
    if stateful {
        assert!(header.contains(&format!("void {f}_Init({f}_State *state);")), "{f}: _Init prototype");
        assert!(header.contains(&format!("void {f}_Step({f}_State *state, const {f}_In *in,")), "{f}: _Step prototype");
    } else {
        assert!(header.contains(&format!(" {f}(")), "{f}: scalar prototype");
    }
    // Traceability: every executable block is tagged in the C it produced.
    let all = format!("{header}\n{source}");
    for b in &m.blocks {
        let sink = b.kind == K::Terminator || (b.kind == K::Probe && !b.ports.iter().any(|p| p.direction == PortDirection::Out));
        if sink || (b.kind == K::Inport && !stateful) {
            continue;
        }
        assert!(all.contains(&format!("aaron:{} ", b.id)), "{f}: block {} ({:?}) not traced in generated C", b.id, b.kind);
    }
}

// ── Project export (optional) ────────────────────────────────────────────────

fn export(dir: &std::path::Path, all: &[(String, Model)]) {
    let root = dir.join("AaronScenarios");
    std::fs::create_dir_all(root.join("models")).unwrap();
    let mut files = Vec::new();
    for (file, m) in all {
        // Layout: column = longest driver chain, row = order within the column.
        let owner: BTreeMap<&str, usize> = m.blocks.iter().enumerate()
            .flat_map(|(i, b)| b.ports.iter().map(move |p| (p.id.as_str(), i))).collect();
        let mut depth = vec![0usize; m.blocks.len()];
        for (i, b) in m.blocks.iter().enumerate() {
            for p in &b.ports {
                if let Some(c) = m.connections.iter().find(|c| c.to_port == p.id) {
                    let j = owner[c.from_port.as_str()];
                    if j < i { depth[i] = depth[i].max(depth[j] + 1); }
                }
            }
        }
        let mut rows: BTreeMap<usize, usize> = BTreeMap::new();
        let layout: serde_json::Map<String, Value> = m.blocks.iter().enumerate().map(|(i, b)| {
            let r = rows.entry(depth[i]).or_insert(0);
            *r += 1;
            (b.id.clone(), json!({ "x": 60 + depth[i] * 240, "y": 40 + (*r - 1) * 150 }))
        }).collect();
        let path = format!("models/{file}.model");
        std::fs::write(root.join(&path), serde_json::to_string_pretty(&json!({ "model": m, "layout": layout })).unwrap()).unwrap();
        files.push(json!({ "path": path, "kind": "model" }));
    }
    let proj = json!({
        "format": "aaron-proj/1",
        "name": "AaronScenarios",
        "compiler": { "entry_model": files[0]["path"], "function_name": all[0].1.name },
        "files": files,
    });
    std::fs::write(root.join("AaronScenarios.proj"), serde_json::to_string_pretty(&proj).unwrap()).unwrap();
    eprintln!("exported {} scenario models to {}", all.len(), root.display());
}

// ── The test ─────────────────────────────────────────────────────────────────

#[test]
fn fifty_embedded_scenarios_match_mil_and_cover_the_library() {
    let scns = scenarios();
    assert_eq!(scns.len(), 50, "scenario count");
    let names: BTreeSet<_> = scns.iter().map(|s| s.name).collect();
    assert_eq!(names.len(), 50, "scenario names must be unique (they are C symbols)");

    // ── Coverage: 100% of kinds and options ──
    let models: Vec<Model> = scns.iter().map(Scn::model).collect();
    let used_kinds: BTreeSet<String> = models.iter().flat_map(|m| m.blocks.iter().map(|b| format!("{:?}", b.kind))).collect();
    let missing: Vec<String> = ALL_KINDS.iter().map(|k| format!("{k:?}")).filter(|k| !used_kinds.contains(k)).collect();
    assert!(missing.is_empty(), "block kinds not covered by any scenario: {missing:?}");
    let used_opts: BTreeSet<String> = models.iter().flat_map(|m| m.blocks.iter().flat_map(used_options)).collect();
    let missing: Vec<String> = all_options().difference(&used_opts).cloned().collect();
    assert!(missing.is_empty(), "block options not covered: {missing:?}");

    // ── Per scenario: validate, generate twice, check code, run MIL ──
    let mut files = Vec::new();
    let mut main = String::from(PRELUDE);
    let mut expected: Vec<(String, String)> = Vec::new();
    let mut report = String::new();
    for (scn, m) in scns.iter().zip(&models) {
        let f = scn.name;
        let graph = validate_model(m).unwrap_or_else(|d| panic!("{f}: model must validate: {d:?}"));
        let b = generate_p1_bundle(m, ENGINE_VERSION).unwrap_or_else(|e| panic!("{f}: generate: {e}"));
        let b2 = generate_p1_bundle(m, ENGINE_VERSION).unwrap();
        assert!(b.source == b2.source && b.header == b2.header, "{f}: generation must be deterministic");
        let stateful = b.header.contains(&format!("{f}_Step("));
        check_code(scn, m, &b.header, &b.source, stateful);
        files.push((format!("{f}.h"), b.header));
        files.push((format!("{f}.c"), b.source));
        writeln!(main, "#include \"{f}.h\"").unwrap();

        let cal = CalibrationSnapshot { revision: "scenario".into(), values: scn.cal.clone() };
        let stim = stimulus(scn);
        let mut state = SimState::new();
        let want: Vec<String> = stim.iter().map(|args| {
            let ins: BTreeMap<_, _> = graph.input_port_ids.iter().cloned().zip(args.iter().copied()).collect();
            render(&tick_step(&mut state, &graph, &ins, &cal).unwrap_or_else(|e| panic!("{f}: MIL: {e:?}")))
        }).collect();

        let out = m.blocks.iter().find(|b| b.kind == K::Outport).unwrap();
        let pr = printer(graph.output_type);
        let mut body = String::new();
        if stateful {
            let inports: Vec<&Block> = m.blocks.iter().filter(|b| b.kind == K::Inport).collect();
            body.push_str(&format!("    {f}_State a, b; {f}_In in; {f}_Out out;\n"));
            let cal_arg = if scn.cal.is_empty() { "" } else { "&cal, " };
            if !scn.cal.is_empty() {
                body.push_str(&format!("    {f}_Cal cal;\n"));
                for blk in m.blocks.iter().filter(|b| b.kind == K::Parameter) {
                    writeln!(body, "    cal.{} = {};", blk.name, c_literal(&scn.cal[&blk.name])).unwrap();
                }
            }
            // Two independent instances, each from _Init: identical runs.
            for inst in ["a", "b"] {
                writeln!(body, "    {f}_Init(&{inst});").unwrap();
                for args in &stim {
                    let sets: String = inports.iter().zip(args).map(|(ib, x)| format!("in.{} = {}; ", ib.name, c_arg(x))).collect();
                    writeln!(body, "    {sets}{f}_Step(&{inst}, &in, {cal_arg}&out); {pr}(out.{});", out.name).unwrap();
                }
                expected.extend(want.iter().enumerate().map(|(t, w)| (format!("{f} [{inst}] tick {t}"), w.clone())));
            }
        } else {
            for (t, args) in stim.iter().enumerate() {
                let a: Vec<String> = args.iter().map(c_arg).collect();
                writeln!(body, "    {pr}({f}({}));", a.join(", ")).unwrap();
                expected.push((format!("{f} tick {t}"), want[t].clone()));
            }
        }
        writeln!(main, "static void run_{f}(void) {{\n{body}}}").unwrap();
        let kinds: BTreeSet<String> = m.blocks.iter().map(|b| format!("{:?}", b.kind)).collect();
        writeln!(report, "  {f:<26} {:<8} {:>2} blocks  {}", if stateful { "stateful" } else { "pure" }, m.blocks.len(), kinds.into_iter().collect::<Vec<_>>().join(",")).unwrap();
        let _ = scn.purpose;
    }

    if let Ok(dir) = std::env::var("AARON_SCENARIOS_EXPORT") {
        let named: Vec<(String, Model)> = scns.iter().zip(&models).enumerate()
            .map(|(i, (s, m))| (format!("S{:02}_{}", i + 1, s.name), m.clone())).collect();
        export(std::path::Path::new(&dir), &named);
    }

    let Some(cc) = find_cc() else {
        eprintln!("SKIP C comparison — no C compiler found (model, code and coverage checks ran)");
        return;
    };
    main.push_str("int main(void) {\n");
    for s in &scns {
        writeln!(main, "    run_{}();", s.name).unwrap();
    }
    main.push_str("    return 0;\n}\n");
    let dir = tempfile::tempdir().unwrap();
    let (got, has_san) = compile_and_run(cc, dir.path(), &main, &files);
    assert_eq!(got.len(), expected.len(), "one output line per tick");
    let mismatches: Vec<String> = expected.iter().zip(&got)
        .filter(|((_, w), g)| w != *g)
        .map(|((case, w), g)| format!("{case}: MIL={w} C={g}"))
        .collect();
    eprintln!(
        "scenarios: 50 models, {} kinds, {} options, {} compared outputs, {} mismatches (sanitizers: {has_san})\n{report}",
        used_kinds.len(), used_opts.len(), got.len(), mismatches.len()
    );
    assert!(mismatches.is_empty(), "MIL/C mismatches:\n{}", mismatches.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}
