use engine::kernel::machine::{Error, Registry};
#[test]
fn airlock() {
    let mut r = Registry::default();
    r.define(1, 2, 0).unwrap();
    r.edge(1, 0, 1, 1).unwrap();
    assert_eq!(r.seal(), Err(Error::InvalidGraph));
    assert_eq!(r.edge(1, 0, 1, 0), Err(Error::Duplicate));
    r.edge(1, 1, 2, 0).unwrap();
    r.seal().unwrap();
    assert_eq!(r.define(2, 1, 0), Err(Error::Sealed));
    r.bind(1, 7).unwrap();
    r.bind(1, 8).unwrap();
    r.dispatch(&[(7, 1)]).unwrap();
    assert!(r.dispatch(&[(7, 2), (8, 2)]).is_err());
    assert_eq!(r.state(7), Some(1));
    r.dispatch(&[(7, 2), (8, 1)]).unwrap();
    assert_eq!(r.state(7), Some(0));
    assert_eq!(r.state(8), Some(1));
    assert!(r.dispose(8));
    assert!(r.dispatch(&[(8, 2)]).is_err());
}

/// 封存要求每个状态都能回到初态：走不回去的终点（这里的“已消耗”）会被拦下。
/// 要终点的图先别用这张表，等有了不查回路的封存再说。
#[test]
fn dead_end_is_refused() {
    let mut r = Registry::default();
    r.define(1, 2, 0).unwrap();
    r.edge(1, 0, 1, 1).unwrap();
    assert_eq!(r.seal(), Err(Error::InvalidGraph));
    assert_eq!(r.bind(1, 1), Err(Error::Unsealed));
}

/// 同一批里同一个实例连走两步，按前一步走到的状态接着走。
#[test]
fn one_batch_chains_steps() {
    let mut r = Registry::default();
    r.define(1, 3, 0).unwrap();
    r.edge(1, 0, 1, 1).unwrap();
    r.edge(1, 1, 1, 2).unwrap();
    r.edge(1, 2, 1, 0).unwrap();
    r.seal().unwrap();
    r.bind(1, 5).unwrap();
    r.dispatch(&[(5, 1), (5, 1)]).unwrap();
    assert_eq!(r.state(5), Some(2));
    assert_eq!(r.dispatch(&[(5, 1), (5, 2)]), Err(Error::InvalidTransition));
    assert_eq!(r.state(5), Some(2));
}
