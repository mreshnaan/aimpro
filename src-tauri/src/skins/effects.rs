//! A skin's `effects/controller.json` parts: surface material, muzzle flash and kill banner (port of upstream
//! `readSkin` in `app/custom-skins.js`). Only shader files listed here are handed to the engine's compiler.

use super::features::{in_range, num, Ctx, MIB, SHADER};
use super::files::check;
use crate::util::json::truthy;
use serde_json::{json, Value};

const MATERIAL_EVENTS: [&str; 6] = ["equip", "reload", "fire", "kill", "milestone", "inspect"];

pub fn controller(ctx: &mut Ctx) {
    if !ctx.exists("effects/controller.json") {
        return;
    }
    let Some(cfg) = ctx.optional("controller", |c| {
        let doc = c.json("effects/controller.json", 512 * 1024)?;
        check(doc.get("version") == Some(&json!(1)), "unsupported effect controller")?;
        Ok(doc)
    }) else {
        return;
    };
    if let Some(material) = cfg.get("material").filter(|m| truthy(Some(m))) {
        ctx.optional("material", |c| material_part(c, material));
    }
    if let Some(flash) = cfg.get("flash").filter(|f| truthy(Some(f))) {
        ctx.optional("flash", |c| flash_part(c, flash));
    }
    // An explicit false hides even the default banner; leaving it out keeps the usual one.
    match cfg.get("banner") {
        Some(Value::Bool(false)) => ctx.flags.push('n'),
        Some(banner) if truthy(Some(banner)) => {
            ctx.optional("banner", |c| banner_part(c, banner));
        }
        _ => {}
    }
}

fn material_part(ctx: &mut Ctx, material: &Value) -> Result<(), String> {
    ctx.checked("effects/surface.hlsl", SHADER)?;
    let event = material.get("event").filter(|e| truthy(Some(e))).and_then(Value::as_str).unwrap_or("inspect");
    let event_ok = material.get("event").filter(|e| truthy(Some(e))).map_or(true, Value::is_string) && MATERIAL_EVENTS.contains(&event);
    check(event_ok, "invalid event")?;
    if ctx.exists("effects/vertex.hlsl") {
        ctx.checked("effects/vertex.hlsl", SHADER)?;
        ctx.flags.push('x');
    }
    ctx.flags.push('s');
    Ok(())
}

/// `n` finite numbers, each above 0 and at most `max`.
fn positive(value: Option<&Value>, n: usize, max: f64) -> bool {
    value.and_then(Value::as_array).is_some_and(|a| a.len() == n && a.iter().all(|x| x.as_f64().is_some_and(|x| x > 0.0 && x <= max)))
}

fn flash_map_ok(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".png").filter(|s| !s.is_empty()) else { return false };
    let first = stem.as_bytes()[0];
    (first.is_ascii_alphanumeric() || matches!(first, b'_' | b'-'))
        && stem.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn flash_part(ctx: &mut Ctx, flash: &Value) -> Result<(), String> {
    ctx.checked("effects/flash.hlsl", SHADER)?;
    let textures = flash.get("textures").and_then(Value::as_array);
    check(positive(flash.get("life"), 2, 10.0) && positive(flash.get("span"), 4, 4096.0) && textures.is_some_and(|t| t.len() == 6),
        "invalid flash")?;
    for name in textures.into_iter().flatten() {
        let name = name.as_str().filter(|n| flash_map_ok(n)).ok_or("invalid flash map")?;
        ctx.checked(&format!("viewmodel/{name}"), super::features::PACK_LIMIT)?;
    }
    ctx.flags.push('m');
    Ok(())
}

fn banner_part(ctx: &mut Ctx, banner: &Value) -> Result<(), String> {
    let seconds_ok = banner.get("seconds").and_then(Value::as_array)
        .is_some_and(|s| s.len() == 2 && s.iter().all(|t| in_range(t.as_f64(), f64::MIN_POSITIVE, 60.0)));
    let intro = banner.get("introFrames").and_then(Value::as_array);
    let frame_ok = |v: &Value| v.as_i64().is_some_and(|k| k > 0 && k <= 120);
    let frames_ok = intro.is_some_and(|i| i.len() == 2 && i.iter().all(frame_ok))
        && banner.get("fps").is_some_and(frame_ok) && banner.get("fadeFrames").is_some_and(frame_ok);
    check(seconds_ok && frames_ok && num(banner, "fps").is_some(), "invalid atlas timing")?;
    ctx.checked("ui/banner.png", 64 * MIB)?;
    ctx.flags.push('b');
    Ok(())
}
