//! 跨平台单实例运行协调模块（零外部依赖、零 `unsafe`）。
//!
//! 仅在用户开启 `settings.single_instance` 时激活（默认关闭）：
//! - 主实例在 `127.0.0.1:0` 建立回环监听，并将 `port` 与随机 64 位十六进制 `token`
//!   写入用户配置目录的 `instance.lock`；
//! - 后续双击打开图片时，次实例读取 `instance.lock` 并向主实例发送
//!   `<token>\t<path>\n`；收到 `OK\n` 后次实例立即退出；
//! - 若主实例已崩溃遗留过期锁文件，连接超时/拒绝后自动接管成为新主实例。

#[cfg(not(target_os = "macos"))]
use std::collections::hash_map::RandomState;
#[cfg(not(target_os = "macos"))]
use std::fs;
#[cfg(not(target_os = "macos"))]
use std::hash::{BuildHasher, Hasher};
#[cfg(not(target_os = "macos"))]
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(not(target_os = "macos"))]
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
#[cfg(any(not(target_os = "macos"), test))]
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "macos"))]
use std::sync::mpsc::{self, Receiver, Sender};
#[cfg(not(target_os = "macos"))]
use std::thread;
#[cfg(not(target_os = "macos"))]
use std::time::Duration;

#[cfg(not(target_os = "macos"))]
use crate::settings;

/// `instance.lock` 内的连接握手信息。
#[cfg(any(not(target_os = "macos"), test))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct LockInfo {
    port: u16,
    token: String,
}

#[cfg(any(not(target_os = "macos"), test))]
impl LockInfo {
    fn to_file_content(&self) -> String {
        format!("{}\n{}\n", self.port, self.token)
    }

    fn parse(content: &str) -> Option<Self> {
        let mut lines = content.lines().map(str::trim).filter(|l| !l.is_empty());
        let port = lines.next()?.parse::<u16>().ok()?;
        let token = lines.next()?;
        if port == 0 || token.len() < 8 {
            return None;
        }
        Some(Self {
            port,
            token: token.to_owned(),
        })
    }
}

/// 编码单行 IPC 请求：`<token>\t<path_or_empty>\n`。
#[cfg(any(not(target_os = "macos"), test))]
fn encode_request(token: &str, path: Option<&Path>) -> String {
    let payload = path
        .and_then(|p| p.to_str())
        .map(|s| s.replace(['\r', '\n'], ""))
        .unwrap_or_default();
    format!("{token}\t{payload}\n")
}

/// 解码单行 IPC 请求并校验令牌；返回 `Some(Option<PathBuf>)` 表示校验通过。
#[cfg(any(not(target_os = "macos"), test))]
fn decode_request(line: &str, expected_token: &str) -> Option<Option<PathBuf>> {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    let (token, rest) = trimmed.split_once('\t')?;
    if token != expected_token {
        return None;
    }
    if rest.is_empty() {
        Some(None)
    } else {
        Some(Some(PathBuf::from(rest)))
    }
}

#[cfg(not(target_os = "macos"))]
fn lock_file_path() -> Option<PathBuf> {
    let settings_path = settings::settings_file_path()?;
    let dir = settings_path.parent()?;
    Some(dir.join("instance.lock"))
}

#[cfg(not(target_os = "macos"))]
fn generate_token() -> String {
    let s1 = RandomState::new();
    let s2 = RandomState::new();
    let mut h1 = s1.build_hasher();
    h1.write_u32(std::process::id());
    let mut h2 = s2.build_hasher();
    h2.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    format!("{:016x}{:016x}", h1.finish(), h2.finish())
}

/// 单实例本地 IPC 单行请求最大允许字节数（64 KiB，防异常本机进程无换行灌流 OOM）。
#[cfg(not(target_os = "macos"))]
const MAX_IPC_LINE_BYTES: u64 = 64 * 1024;
/// 单实例本地 IPC 响应行最大允许字节数（256 B）。
#[cfg(not(target_os = "macos"))]
const MAX_IPC_RESP_BYTES: u64 = 256;

/// 尝试将打开请求转发给已在运行的 ViewRS 主实例。
///
/// 返回 `true` 表示主实例已成功接收并确认（当前进程应立即退出）。
#[cfg(not(target_os = "macos"))]
pub fn try_forward_to_existing(path: Option<&Path>) -> bool {
    let Some(lock_path) = lock_file_path() else {
        return false;
    };
    let Ok(raw) = fs::read_to_string(&lock_path) else {
        return false;
    };
    let Some(info) = LockInfo::parse(&raw) else {
        return false;
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, info.port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(150)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

    let req = encode_request(&info.token, path);
    if stream.write_all(req.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }

    let reader = BufReader::new(stream);
    let mut resp = String::new();
    reader.take(MAX_IPC_RESP_BYTES).read_line(&mut resp).is_ok() && resp.trim() == "OK"
}

/// 主实例单实例锁守卫与消息接收端；Drop 时清理自己的 `instance.lock`。
#[cfg(not(target_os = "macos"))]
pub struct SingleInstanceServer {
    pub receiver: Receiver<Option<PathBuf>>,
    lock_path: PathBuf,
    token: String,
}

#[cfg(not(target_os = "macos"))]
impl Drop for SingleInstanceServer {
    fn drop(&mut self) {
        if let Ok(content) = fs::read_to_string(&self.lock_path)
            && LockInfo::parse(&content).is_some_and(|info| info.token == self.token)
        {
            let _ = fs::remove_file(&self.lock_path);
        }
    }
}

/// 启动主实例回环监听器并写入 `instance.lock`。
#[cfg(not(target_os = "macos"))]
pub fn start_server() -> Option<SingleInstanceServer> {
    let lock_path = lock_file_path()?;
    if let Some(parent) = lock_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let token = generate_token();
    let info = LockInfo {
        port,
        token: token.clone(),
    };
    if fs::write(&lock_path, info.to_file_content()).is_err() {
        return None;
    }

    let (tx, rx): (Sender<Option<PathBuf>>, Receiver<Option<PathBuf>>) = mpsc::channel();
    let expected_token = token.clone();
    let _ = thread::Builder::new()
        .name("viewrs-single-instance".to_owned())
        .spawn(move || {
            for incoming in listener.incoming() {
                let Ok(mut stream) = incoming else {
                    continue;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
                let Ok(cloned) = stream.try_clone() else {
                    continue;
                };
                let reader = BufReader::new(cloned);
                let mut line = String::new();
                if reader
                    .take(MAX_IPC_LINE_BYTES)
                    .read_line(&mut line)
                    .is_err()
                {
                    continue;
                }
                if let Some(maybe_path) = decode_request(&line, &expected_token) {
                    let _ = stream.write_all(b"OK\n");
                    let _ = stream.flush();
                    if tx.send(maybe_path).is_err() {
                        break;
                    }
                }
            }
        });

    Some(SingleInstanceServer {
        receiver: rx,
        lock_path,
        token,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_info_roundtrips_and_rejects_invalid() {
        let info = LockInfo {
            port: 54321,
            token: "0123456789abcdef0123456789abcdef".to_owned(),
        };
        let raw = info.to_file_content();
        assert_eq!(LockInfo::parse(&raw), Some(info));
        assert_eq!(LockInfo::parse("0\nabcdef123456\n"), None);
        assert_eq!(LockInfo::parse("12345\nshort\n"), None);
        assert_eq!(LockInfo::parse("notaport\nabcdef123456\n"), None);
    }

    #[test]
    fn request_encode_decode_checks_token_and_preserves_utf8_paths() {
        let tok = "deadbeefcafebabe";
        let path = Path::new(r"D:\图片集\测试 风景.png");
        let encoded = encode_request(tok, Some(path));
        assert_eq!(
            decode_request(&encoded, tok),
            Some(Some(path.to_path_buf()))
        );
        assert_eq!(decode_request(&encoded, "wrongtoken"), None);

        let empty = encode_request(tok, None);
        assert_eq!(decode_request(&empty, tok), Some(None));
    }
}
