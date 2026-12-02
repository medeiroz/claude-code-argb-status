mod common;

use argb_status::config::Config;
use argb_status::frame::{encode, render, View, ViewItem};
use common::config_from;
use serde_json::{json, Value};

fn fx(id: &str, color: &str, extra: Value) -> Value {
    let mut base = json!({ "id": id, "name": id, "color": color, "color2": null, "style": "blink", "times": 3, "periodMs": 1000, "zone": "all" });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    base
}

/// General brightness 100 keeps the sums direct.
fn cfg(extra: Value) -> Config {
    let mut user = json!({
        "brightness": 100, "rules": [],
        "effects": [fx("red", "#ff0000", json!({})), fx("green", "#00ff00", json!({})), fx("soft", "#c86400", json!({ "style": "pulse" })),
            fx("two", "#00ff00", json!({ "color2": "#0000ff" })), fx("frames", "#ff0000", json!({ "zone": "frames" }))],
    });
    user.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    config_from(user)
}

fn item(effect: &str, since: i64, session: &str, slot: usize) -> ViewItem {
    ViewItem { session: session.into(), effect: effect.into(), since, slot, project: String::new() }
}

fn view(items: Vec<ViewItem>) -> View {
    View { items }
}

fn led(items: Vec<ViewItem>, now: i64, config: &Config, index: usize) -> String {
    render(&view(items), now, 720, config).unwrap()[index].clone()
}

#[test]
fn with_nothing_to_say_there_is_no_overlay() {
    assert!(render(&view(vec![]), 0, 720, &cfg(json!({}))).is_none());
}

#[test]
fn an_effect_paints_every_led_with_its_colour() {
    let leds = render(&view(vec![item("red", 0, "s1", 0)]), 0, 720, &cfg(json!({}))).unwrap();
    assert_eq!(leds.len(), 20);
    assert!(leds.iter().all(|c| c == "ff0000ff"));
}

#[test]
fn the_general_brightness_scales_the_colour() {
    assert_eq!(led(vec![item("red", 0, "s1", 0)], 0, &cfg(json!({ "brightness": 50 })), 0), "800000ff");
}

#[test]
fn blink_is_dark_in_the_second_half_of_each_period() {
    let config = cfg(json!({}));
    let at = |now| led(vec![item("red", 0, "s1", 0)], now, &config, 0);
    assert_eq!([at(0), at(750), at(1000)], ["ff0000ff", "000000ff", "ff0000ff"]);
}

#[test]
fn pulse_rises_from_dim_to_full_and_falls_back_never_off() {
    let config = cfg(json!({}));
    let at = |now| led(vec![item("soft", 0, "s1", 0)], now, &config, 0);
    assert_eq!([at(0), at(500), at(1000)], ["321900ff", "c86400ff", "321900ff"]);
}

#[test]
fn a_second_colour_takes_every_other_turn() {
    let config = cfg(json!({}));
    let at = |now| led(vec![item("two", 0, "s1", 0)], now, &config, 0);
    assert_eq!([at(0), at(1000), at(2000)], ["00ff00ff", "0000ffff", "00ff00ff"]);
}

/// A runner light: one lap takes 600 ms, so the head moves a LED every 100 ms on a ring of six.
fn runner(zone: &str) -> Config {
    cfg(json!({ "effects": [fx("run", "#00ff00", json!({ "style": "chase", "periodMs": 600, "zone": zone }))] }))
}

fn lap(config: &Config, now: i64) -> Vec<String> {
    render(&view(vec![item("run", 0, "s1", 0)]), now, 720, config).unwrap()
}

#[test]
fn chase_runs_a_light_around_the_ring_with_a_tail_and_keeps_the_rest_dark() {
    let config = runner("rings");
    let leds = lap(&config, 0);
    // the head, the two LEDs behind it fading, and the others dark (opaque black hides the effect underneath)
    assert_eq!([&leds[0], &leds[5], &leds[4], &leds[3], &leds[1]], ["00ff00ff", "00aa00ff", "005500ff", "000000ff", "000000ff"]);
    assert_eq!(leds[6], "00000000", "outside the zone it stays transparent");
    // half a lap later the head is on the opposite LED
    let leds = lap(&config, 300);
    assert_eq!([&leds[3], &leds[2], &leds[4], &leds[0]], ["00ff00ff", "00aa00ff", "000000ff", "000000ff"]);
}

#[test]
fn a_chase_comes_back_to_where_it_began_after_a_lap() {
    let config = runner("rings");
    assert_eq!(lap(&config, 0), lap(&config, 600));
    assert_eq!(lap(&config, 0), lap(&config, 1800));
}

#[test]
fn a_chase_over_everything_runs_each_group_together_and_darkens_the_rest() {
    let leds = lap(&runner("all"), 0);
    // rings, frames and the rear fan each have their runner; the LEDs nothing is wired to are dark
    assert_eq!([&leds[0], &leds[6], &leds[12]], ["00ff00ff", "00ff00ff", "00ff00ff"]);
    assert_eq!([&leds[16], &leds[19], &leds[2]], ["000000ff", "000000ff", "000000ff"]);
}

#[test]
fn a_chase_is_dimmed_by_the_general_brightness() {
    let config = cfg(json!({ "brightness": 50, "effects": [fx("run", "#00ff00", json!({ "style": "chase", "periodMs": 600, "zone": "rings" }))] }));
    assert_eq!(lap(&config, 0)[0], "008000ff");
}

fn styled(extra: Value) -> Config {
    let mut base = json!({ "style": "chase", "periodMs": 600, "zone": "rings" });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    cfg(json!({ "effects": [fx("run", "#00ff00", base)] }))
}

#[test]
fn the_background_is_the_colour_the_dark_leds_take_and_the_tail_blends_into_it() {
    let leds = lap(&styled(json!({ "background": "#0000ff" })), 0);
    // dark LEDs show the background; the head the accent; the tail is a mix of the two
    assert_eq!([&leds[1], &leds[0], &leds[5]], ["0000ffff", "00ff00ff", "00aa55ff"]);
}

#[test]
fn the_tail_can_be_shorter_or_longer() {
    let short = lap(&styled(json!({ "tail": 25 })), 0);
    assert_eq!([&short[0], &short[5], &short[4]], ["00ff00ff", "005500ff", "000000ff"]);
    // a tail round the whole ring leaves no LED dark: each one is dimmer the further it is behind the head
    let long = lap(&styled(json!({ "tail": 100 })), 0);
    let green = |led: &String| u8::from_str_radix(&led[2..4], 16).unwrap();
    assert!(green(&long[5]) > green(&long[3]) && green(&long[3]) > green(&long[1]) && green(&long[1]) > 0);
}

#[test]
fn the_light_can_run_the_other_way() {
    let config = styled(json!({ "reverse": true }));
    let leds = lap(&config, 0);
    assert_eq!([&leds[5], &leds[0], &leds[4]], ["00ff00ff", "00aa00ff", "000000ff"]);
    // a LED later it has moved down, not up
    assert_eq!(lap(&config, 100)[4], "00ff00ff");
}

#[test]
fn a_zone_limits_the_leds_and_leaves_the_rest_transparent() {
    let leds = render(&view(vec![item("frames", 0, "s1", 0)]), 0, 720, &cfg(json!({}))).unwrap();
    let lit: Vec<bool> = leds.iter().map(|c| c != "00000000").collect();
    assert_eq!(lit, (0..20).map(|i| (6..12).contains(&i)).collect::<Vec<bool>>());
}

#[test]
fn the_first_item_is_on_top_and_others_show_where_it_does_not_reach() {
    let leds = render(&view(vec![item("frames", 0, "s1", 0), item("green", 0, "b", 0)]), 0, 720, &cfg(json!({}))).unwrap();
    assert_eq!([&leds[0], &leds[6]], ["00ff00ff", "ff0000ff"]);
}

#[test]
fn rotate_mode_shows_what_just_arrived_then_takes_turns_between_sessions() {
    let config = cfg(json!({ "sessions": { "mode": "rotate", "rotateSec": 4 } }));
    let old = || vec![item("red", 0, "a", 0), item("green", 0, "b", 0)];
    assert_eq!([led(old(), 8_000, &config, 0), led(old(), 12_000, &config, 0)], ["ff0000ff", "00ff00ff"]);
    let arrived = vec![item("red", 0, "a", 0), item("green", 12_000, "b", 0)];
    assert_eq!(led(arrived, 12_000, &config, 0), "00ff00ff");
}

#[test]
fn slices_mode_gives_each_session_its_own_pair_of_leds_with_its_most_important_effect() {
    let config = cfg(json!({ "sessions": { "mode": "slices" } }));
    let leds = render(&view(vec![item("red", 0, "a", 0), item("green", 0, "a", 0), item("green", 0, "b", 3)]), 0, 720, &config).unwrap();
    assert_eq!([&leds[0], &leds[6], &leds[3], &leds[9], &leds[1]], ["ff0000ff", "ff0000ff", "00ff00ff", "00ff00ff", "00000000"]);
}

#[test]
fn when_two_sessions_share_a_slot_the_most_important_one_shows() {
    let config = cfg(json!({ "sessions": { "mode": "slices" } }));
    assert_eq!(led(vec![item("red", 0, "a", 0), item("green", 0, "b", 0)], 0, &config, 0), "ff0000ff");
}

#[test]
fn disabled_integration_paints_nothing() {
    assert!(render(&view(vec![item("red", 0, "s1", 0)]), 0, 720, &cfg(json!({ "enabled": false }))).is_none());
}

#[test]
fn quiet_hours_paint_nothing_also_across_midnight() {
    let config = cfg(json!({ "quietHours": ["23:00", "08:00"] }));
    let at = |hour: u32| render(&view(vec![item("red", 0, "s1", 0)]), 0, hour * 60, &config);
    assert!(at(2).is_none());
    assert!(at(12).is_some());
}

#[test]
fn encodes_the_packet_the_signalrgb_plugin_expects() {
    let packet = encode(&vec!["ff1c00ff".to_string(); 20], 500);
    assert_eq!(packet.len(), "CARG1:500:".len() + 160);
    assert!(packet.starts_with("CARG1:500:ff1c00ffff1c00ff"));
}
