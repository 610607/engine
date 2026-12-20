//! 卡牌集合（`rules::cards`）：拿一副吃墩扑克和一套收藏卡来用，和提需求的游戏无关。
use engine::rules::cards::{compare, Decimal, Kind::*, Preference::*, Rows, Schema, Spec};
use serde_json::{from_value, json, Value};
use std::cmp::Ordering;

fn rows(v: Value) -> Rows {
    from_value(v).unwrap()
}
fn spec(v: Value) -> Spec {
    from_value(v).unwrap()
}

#[test]
fn trick_taking_deck() {
    let schema = Schema(&[("suit", Scalar), ("pip", Number), ("sets", List)]);
    let rows = rows(json!({
        "a":{"suit":"clubs","pip":10,"sets":["red","black"]},
        "b":{"suit":"clubs","pip":2,"sets":["black"]},
        "c":{"suit":"hearts","pip":3,"sets":[]}
    }));
    let q = spec(
        json!({"groups":["suit"],"sort":"pip","filters":[{"field":"sets","op":"has","value":"black"}]}),
    );
    let view = schema.query(&rows, &q).unwrap();
    assert_eq!(view["children"][0]["keys"], json!(["b", "a"]));
    let edit = schema.edit(
        &rows,
        json!({"hand":{"entries":["c"]},"entry":{"entries":view["keys"]},"to":[]}),
    );
    assert_eq!(edit["tree"]["keys"], json!(["c", "b", "a"]));
    assert_eq!(schema.facets(&rows)["pip"]["values"], json!([2, 3, 10]));
    for (rule, expected) in [(Higher, 1), (Lower, -1)] {
        assert_eq!(
            compare(&rows["a"], &rows["b"], &[("pip", rule)])["pip"],
            expected
        );
    }
    assert!(schema
        .query(&rows, &spec(json!({"sort":"unknown"})))
        .is_err());
}

#[test]
fn scoped_query_preserves_reference_order() {
    let schema = Schema(&[("colors", List)]);
    let rows =
        rows(json!({"x":{"colors":["red"]},"y":{"colors":["blue"]},"z":{"colors":["green"]}}));
    let q = spec(
        json!({"scope":["z","y","x","x","absent"],"filters":[{"field":"colors","op":"in","value":["red","green"]}]}),
    );
    assert_eq!(schema.query(&rows, &q).unwrap()["keys"], json!(["z", "x"]));
}

/// 数按十进制原样比：小数、负数、指数写法、超过浮点精度的大整数都对。
#[test]
fn numbers_compare_exactly() {
    let d = |s: &str| Decimal::parse(s).unwrap();
    let order = [
        "-1e3",
        "-12.5",
        "-0.07",
        "0",
        "7e-9",
        "0.5",
        "2",
        "2.8",
        "10",
        "1.5e2",
        "9007199254740992",
        "9007199254740993",
        "1e20",
    ];
    for (i, a) in order.iter().enumerate() {
        for (j, b) in order.iter().enumerate() {
            assert_eq!(d(a).cmp(&d(b)), i.cmp(&j), "{a} 和 {b}");
        }
    }
    for (a, b) in [
        ("1.50", "1.5"),
        ("-0", "0"),
        ("100", "1e2"),
        ("0.001", "1E-3"),
        ("0.0", "0e5"),
    ] {
        assert_eq!(d(a).cmp(&d(b)), Ordering::Equal, "{a} 和 {b}");
    }
    for bad in ["", "-", "abc", "1.2.3", ".5", "1e", "0x10"] {
        assert!(Decimal::parse(bad).is_none(), "{bad}");
    }
}

/// 收藏卡：价格带小数，筛选、排序、分面、比较都按数的大小来，不按写法。
#[test]
fn prices_filter_sort_and_compare() {
    let schema = Schema(&[("price", Number), ("year", Number), ("set", Scalar)]);
    let rows = rows(json!({
        "ace":{"price":2.8,"year":1999,"set":"base"},
        "bat":{"price":10,"year":2004,"set":"base"},
        "cat":{"price":2.75,"year":1999,"set":"jungle"},
        "dog":{"price":null,"year":2010,"set":"jungle"},
        "eel":{"price":-1.5,"year":2001,"set":"promo"}
    }));
    let keys = |q: Value| schema.query(&rows, &spec(q)).unwrap()["keys"].clone();
    // 没有价格的排最后，升降序都是
    assert_eq!(
        keys(json!({"sort":"price"})),
        json!(["eel", "cat", "ace", "bat", "dog"])
    );
    assert_eq!(
        keys(json!({"sort":"price","desc":true})),
        json!(["bat", "ace", "cat", "eel", "dog"])
    );
    assert_eq!(
        keys(json!({"filters":[{"field":"price","op":"min","value":2.8}]})),
        json!(["ace", "bat"])
    );
    assert_eq!(
        keys(json!({"filters":[{"field":"price","op":"max","value":2.75}]})),
        json!(["cat", "eel"])
    );
    // 10 和 10.0 是同一个数
    assert_eq!(
        keys(json!({"filters":[{"field":"price","op":"eq","value":10.0}]})),
        json!(["bat"])
    );
    assert_eq!(
        schema.facets(&rows)["price"],
        json!({"values":[-1.5, 2.75, 2.8, 10],"ops":["eq","min","max"]})
    );
    assert_eq!(schema.facets(&rows)["set"]["ops"], json!(["eq"]));
    let score = compare(
        &rows["ace"],
        &rows["cat"],
        &[("price", Lower), ("year", Higher), ("set", Higher)],
    );
    // 便宜的好：2.8 比 2.75 贵，记 -1；年份一样记 0；不是数的字段不比
    assert_eq!(score, json!({"price":-1,"year":0}));
    // 没写进字段表的字段不能拿来筛、排、分组
    for q in [
        json!({"groups":["owner"]}),
        json!({"filters":[{"field":"owner","op":"eq","value":1}]}),
        json!({"filters":[{"field":"price","op":"near","value":1}]}),
        json!({"groups":["set","set"]}),
    ] {
        assert!(schema.query(&rows, &spec(q)).is_err());
    }
}

/// 引用树的编辑：要么整个成功，要么旧树原样。
#[test]
fn hand_edits_are_all_or_nothing() {
    let schema = Schema(&[("suit", Scalar)]);
    let rows = rows(json!({"a":{"suit":"s"},"b":{"suit":"s"},"c":{"suit":"h"},"d":{"suit":"h"}}));
    let hand = json!({"entries":["a",{"name":"红桃","entries":["c","d"]},"b"]});
    let edit = |req: Value| schema.edit(&rows, req);
    // 堆里抽走一张，只剩一张时退回单牌
    let out = edit(json!({"hand":hand,"from":[1,0],"to":[],"at":0,"compact":true}));
    assert_eq!(out["ok"], true);
    assert_eq!(out["hand"], json!({"entries":["c","a","d","b"]}));
    assert_eq!(out["tree"]["keys"], json!(["c", "a", "d", "b"]));
    // 两张并成一堆
    let out = edit(json!({"hand":hand,"from":[2],"to":[],"at":0,"pair":"黑桃"}));
    assert_eq!(
        out["hand"],
        json!({"entries":[{"name":"黑桃","entries":["a","b"]},{"name":"红桃","entries":["c","d"]}]})
    );
    // 整批装成一堆：路径都指原来的树
    let out = edit(json!({"hand":hand,"to":[],"at":0,"bundle":"新堆",
        "batch":[{"entry":"a","from":[0]},{"entry":"d","from":[1,1]}]}));
    assert_eq!(
        out["hand"],
        json!({"entries":[{"name":"新堆","entries":["a","d"]},"c","b"]})
    );
    // 拒绝的几种：把堆放进自己里面、同一处放两张一样的、不认识的卡、路径过期、请求里多了字段
    for (req, err) in [
        (json!({"hand":hand,"from":[1],"to":[1]}), "cycle"),
        (json!({"hand":hand,"entry":"a","to":[]}), "duplicate"),
        (json!({"hand":hand,"entry":"zzz","to":[]}), "source"),
        (json!({"hand":hand,"from":[9],"to":[]}), "source"),
        (
            json!({"hand":hand,"to":[],"batch":[{"entry":"b","from":[0]}]}),
            "source",
        ),
        (json!({"hand":hand,"from":[0],"to":[],"at":9}), "target"),
        (json!({"hand":hand,"from":[0],"to":[],"extra":1}), "invalid"),
    ] {
        assert_eq!(edit(req.clone()), json!({"ok":false,"err":err}), "{req}");
    }
    // 额外的地址只在写明成员的引用里有效，不进筛选结果
    let refs = ["tool:sort".to_string()].into();
    let out = schema.edit_refs(
        &rows,
        json!({"hand":hand,"entry":"tool:sort","to":[]}),
        &refs,
    );
    assert_eq!(
        out["tree"]["keys"],
        json!(["a", "c", "d", "b", "tool:sort"])
    );
    assert_eq!(
        schema.query_refs(&rows, &spec(json!({})), &refs).unwrap()["keys"],
        json!(["a", "b", "c", "d"])
    );
}
