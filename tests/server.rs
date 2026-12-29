use redis_like_features::server::serve;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::{timeout, Duration},
};

async fn server() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve(listener));
    addr
}

async fn exchange(addr: std::net::SocketAddr, request: &[u8]) -> Vec<u8> {
    timeout(Duration::from_secs(5), async {
        let mut socket = TcpStream::connect(addr).await.unwrap();
        socket.write_all(request).await.unwrap();
        socket.shutdown().await.unwrap();
        let mut response = Vec::new();
        socket.read_to_end(&mut response).await.unwrap();
        response
    })
    .await
    .unwrap()
}
async fn check(input: &[u8], expected: &[u8]) {
    assert_eq!(exchange(server().await, input).await, expected);
}

#[tokio::test]
async fn strings() {
    check(b"*3\r\n$3\r\nsEt\r\n$3\r\n\xff k\r\n$4\r\n\0\xfe\r\n\r\n*2\r\n$3\r\nGET\r\n$3\r\n\xff k\r\n",b"+OK\r\n$4\r\n\0\xfe\r\n\r\n").await;
}
#[tokio::test]
async fn increment() {
    check(b"incr x\nINCR x\nSET x 9223372036854775807\nINCR x\nGET x\n",b":1\r\n:2\r\n+OK\r\n-ERR value is not an integer or out of range\r\n$19\r\n9223372036854775807\r\n").await;
}
#[tokio::test]
async fn lists() {
    check(
        b"LPUSH x a\nRPUSH x b\nlrange x 0 -1\nLPOP x\nRPOP x\nEXISTS x\n",
        b":1\r\n:2\r\n*2\r\n$1\r\na\r\n$1\r\nb\r\n$1\r\na\r\n$1\r\nb\r\n:0\r\n",
    )
    .await;
}
#[tokio::test]
async fn sets() {
    check(
        b"SADD s a\nSADD s a\nSMEMBERS s\nSISMEMBER s a\nSREM s a\nSREM s a\n",
        b":1\r\n:0\r\n*1\r\n$1\r\na\r\n:1\r\n:1\r\n:0\r\n",
    )
    .await;
}
#[tokio::test]
async fn sorted_sets() {
    check(b"ZADD z 2 b\nZADD z 1 a\nZRANGE z 0 -1 WiThScOrEs\nZADD z 3 a\nZSCORE z a\nZREM z b\nZRANGE z 0 1\n",b":1\r\n:1\r\n*4\r\n$1\r\na\r\n$1\r\n1\r\n$1\r\nb\r\n$1\r\n2\r\n:0\r\n$1\r\n3\r\n:1\r\n*1\r\n$1\r\na\r\n").await;
}
#[tokio::test]
async fn namespaces() {
    for create in ["SET x a", "SADD x a", "ZADD x 1 a", "LPUSH x a"] {
        let reply = exchange(
            server().await,
            format!("{create}\nEXISTS x\nDEL x\nEXISTS x\nDEL x\n").as_bytes(),
        )
        .await;
        assert!(reply.ends_with(b":1\r\n:1\r\n:0\r\n:0\r\n"));
    }
    check(
        b"SET x a\nSADD x a\nZADD x 1 a\nLPUSH x a\nDEL x\nEXISTS x\n",
        b"+OK\r\n:1\r\n:1\r\n:1\r\n:1\r\n:0\r\n",
    )
    .await;
}
#[tokio::test]
async fn expiry() {
    let addr = server().await;
    assert_eq!(
        exchange(addr, b"SET k a EXP 1\nSET k b\nSET j c exp 1\n").await,
        b"+OK\r\n+OK\r\n+OK\r\n"
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(
        exchange(addr, b"GET k\nGET j\nEXISTS j\n").await,
        b"$1\r\nb\r\n$-1\r\n:0\r\n"
    );
}
#[tokio::test]
async fn unknown() {
    check(b"bogus\nGET missing\n", b"-ERR unknown command\r\n$-1\r\n").await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_increments() {
    let addr = server().await;
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..16 {
        tasks.spawn(async move {
            let reply = exchange(addr, &b"INCR n\n".repeat(50)).await;
            assert_eq!(reply.iter().filter(|&&v| v == b':').count(), 50);
        });
    }
    while let Some(result) = tasks.join_next().await {
        result.unwrap();
    }
    assert_eq!(exchange(addr, b"GET n\n").await, b"$3\r\n800\r\n");
}
