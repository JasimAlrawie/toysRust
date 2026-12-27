//! Compares zone calculations with PowerToys' own code, recorded by `oracle/zones/build.sh`.
use serde_json::{Value, json};
use toysrust::zones::*;

fn rect(v: &Value) -> Rect {
    let n = |i: usize| v[i].as_i64().unwrap() as i32;
    Rect::new(n(0), n(1), n(2), n(3))
}
fn ints(v: &Value) -> Vec<i32> {
    v.as_array().unwrap().iter().map(|v| v.as_i64().unwrap() as i32).collect()
}
fn arr(r: Rect) -> Value {
    json!([r.left, r.top, r.right, r.bottom])
}

#[test]
fn matches_powertoys() {
    let (mut layouts, mut points, mut moves, mut orders) = (0, 0, 0, 0);
    for line in include_str!("data/zones.jsonl").lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let int = |k: &str| v[k].as_i64().unwrap() as i32;
        if v.get("kind").is_some() {
            let data = LayoutData { uuid: Guid::default(), kind: Kind::ALL[int("kind") as usize].0, show_spacing: v["show"].as_bool().unwrap(), spacing: int("spacing"), zone_count: int("count"), radius: int("radius") };
            let shape = if v["grid"].is_object() {
                let g = &v["grid"];
                Some(Shape::Grid { rows: ints(&g["rows"]), columns: ints(&g["columns"]), map: g["map"].as_array().unwrap().iter().map(ints).collect() })
            } else if v["canvas"].is_object() {
                let c = &v["canvas"];
                let zones = c["zones"].as_array().unwrap().iter().map(|z| ints(z).try_into().unwrap()).collect();
                Some(Shape::Canvas { size: (ints(&c["ref"])[0], ints(&c["ref"])[1]), zones })
            } else {
                None
            };
            let size = ints(&v["size"]);
            let layout = Layout::new(data, shape.as_ref(), size[0], size[1], int("dpi") as u32);
            let zones: Vec<Value> = layout.zones.iter().map(|(i, r)| json!([i, arr(*r)])).collect();
            assert_eq!(json!(zones), v["zones"], "zones of {line}");
            let mut last = vec![];
            for p in v["points"].as_array().unwrap() {
                let (x, y) = (p[0].as_i64().unwrap() as i32, p[1].as_i64().unwrap() as i32);
                let mut hit = vec![];
                for a in 0..4 {
                    hit = layout.at(x, y, Overlap::from_index(a));
                    assert_eq!(json!(hit), p[2 + a as usize], "rule {a} at {x},{y} of {line}");
                }
                let range = layout.range(&last, &hit);
                assert_eq!((json!(range), arr(layout.bounds(&range))), (p[6].clone(), p[7].clone()), "range at {x},{y} of {line}");
                last = hit;
                points += 1;
            }
            layouts += 1;
        } else if v.get("key").is_some() {
            let arrow = [Arrow::Left, Arrow::Up, Arrow::Right, Arrow::Down][int("key") as usize - 0x25];
            let (from, rects) = (rect(&v["window"]), v["rects"].as_array().unwrap().iter().map(rect).collect::<Vec<_>>());
            assert_eq!(next_by_position(arrow, &from, &rects).unwrap_or(rects.len()) as i32, int("next"), "{line}");
            assert_eq!(arr(wrap_around(arrow, &from, &Rect::new(0, 0, 1920, 1040))), v["cycled"], "{line}");
            moves += 1;
        } else {
            let rects: Vec<Rect> = v["monitors"].as_array().unwrap().iter().map(rect).collect();
            assert_eq!(json!(order_monitors(&rects)), v["order"], "{line}");
            orders += 1;
        }
    }
    println!("{layouts} layouts, {points} points, {moves} moves, {orders} monitor sets");
    assert!(layouts > 200 && points > 2000 && moves == 600 && orders == 200, "recording is incomplete");
}

#[test]
fn guid_text_and_registry_forms() {
    let text = "{12AB34CD-56EF-4155-B419-0123456789A0}";
    let g = Guid::parse(text).unwrap();
    assert_eq!(g.to_string(), text);
    assert_eq!(Guid::parse(&text.to_lowercase()), Some(g));
    assert_eq!(Guid::from_bytes([0xCD, 0x34, 0xAB, 0x12, 0xEF, 0x56, 0x55, 0x41, 0xB4, 0x19, 0x01, 0x23, 0x45, 0x67, 0x89, 0xA0]), g);
    for bad in ["", "{}", "12AB34CD-56EF-4155-B419-0123456789A0", "{12AB34CD-56EF-4155-B419-0123456789A}", "{12AB34CD+56EF-4155-B419-0123456789A0}"] {
        assert_eq!(Guid::parse(bad), None, "{bad}");
    }
}

#[test]
fn window_property_masks() {
    for set in [vec![], vec![0], vec![63], vec![64], vec![0, 5, 63, 64, 127]] {
        assert_eq!(from_mask(to_mask(&set)), set);
    }
}
