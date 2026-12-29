use redis_like_features::{command::Engine, protocol::read_request};

#[tokio::test]
async fn valid_and_binary() {
    let mut input = &b"*3\r\n$3\r\nSET\r\n$3\r\na \xff\r\n$5\r\n\0\r\n \xfe\r\n"[..];
    let args = read_request(&mut input).await.unwrap().unwrap();
    assert_eq!(
        args,
        [b"SET".to_vec(), b"a \xff".to_vec(), b"\0\r\n \xfe".to_vec()]
    );
    assert!(input.is_empty());
}
#[tokio::test]
async fn malformed() {
    for mut input in [
        b"*0\r\n".as_slice(),
        b"*-1\r\n",
        b"*1\n$1\r\na\r\n",
        b"*1\r\n+OK\r\n",
        b"*1\r\n$-1\r\n",
        b"*1\r\n$3\r\nab",
        b"*1\r\n$1\r\naXX",
        b"*1\r\n$9999999999999999999999\r\n",
    ] {
        assert!(read_request(&mut input).await.is_err());
    }
}
#[tokio::test]
async fn pipeline() {
    let mut input = &b"*2\r\n$3\r\nGET\r\n$0\r\n\r\n*1\r\n$3\r\nDEL\r\nget k\n"[..];
    assert_eq!(
        read_request(&mut input).await.unwrap().unwrap(),
        [b"GET".to_vec(), vec![]]
    );
    assert_eq!(
        read_request(&mut input).await.unwrap().unwrap(),
        [b"DEL".to_vec()]
    );
    assert_eq!(
        read_request(&mut input).await.unwrap().unwrap(),
        [b"get".to_vec(), b"k".to_vec()]
    );
    assert!(read_request(&mut input).await.unwrap().is_none());
}
#[tokio::test]
async fn wrong_arity() {
    let mut input = &b"set k\r\nGET a b\nZRANGE k 0\n"[..];
    let engine = Engine::default();
    while let Some(args) = read_request(&mut input).await.unwrap() {
        assert_eq!(
            engine.execute(&args).await,
            b"-ERR wrong number of arguments\r\n"
        );
    }
}
