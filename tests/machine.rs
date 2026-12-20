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
