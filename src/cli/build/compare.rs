use super::*;

pub(crate) fn compare(args: CompareArgs) -> i32 {
    let files = vec![args.a, args.b];
    let json_out = args.json;
    let limit: u8 = args.max_delta.unwrap_or(2);
    let mut decoded = Vec::new();
    for file in &files {
        match crate::asset::decode(Path::new(file)) {
            Ok((width, height, rgba)) => decoded.push((width, height, rgba)),
            Err(e) => {
                eprintln!("deck compare: {e}");
                return 2;
            }
        }
    }
    let (aw, ah, a) = &decoded[0];
    let (bw, bh, b) = &decoded[1];
    if (aw, ah) != (bw, bh) {
        eprintln!("deck compare: {aw}x{ah} vs {bw}x{bh}");
        return 2;
    }
    let stats = match crate::pngdiff::compare_rgba(a, b, *aw, *ah, limit) {
        Ok(stats) => stats,
        Err(e) => {
            eprintln!("deck compare: {e}");
            return 2;
        }
    };
    let max_delta = stats.max_delta;
    let differing = stats.differing;
    let over = stats.over_limit;
    let ok = over == 0;
    if json_out {
        println!(
            "{}",
            json!({
                "ok": ok,
                "a": files[0],
                "b": files[1],
                "width": aw,
                "height": ah,
                "max_delta": max_delta,
                "differing": differing,
                "over_limit": over,
                "limit": limit,
            })
        );
    } else if ok {
        println!(
            "ok: {aw}x{ah}, max channel delta {max_delta}, {differing} pixel(s) differ (limit {limit})"
        );
    } else {
        eprintln!(
            "deck compare: {over} pixel(s) exceed delta {limit} (max {max_delta}) in {aw}x{ah}"
        );
    }
    if ok { 0 } else { 1 }
}
