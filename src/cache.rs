//! 有上限的旋转感知 LRU 内存缓存、全量轻量缩略图缓存与后台预加载工作线程。
//!
//! - 主图全尺寸缓存：复合键 `(文件路径, 顺时针 90° 旋转次数 % 4)`，前后各 `PRELOAD_RADIUS` 张后台预加载。
//! - 缩略图缓存：最长边 `THUMBNAIL_MAX_EDGE`（160px），从当前索引向两侧辐射至文件夹内**全部**图片，
//!   避免第 4 张及后续缩略图因原图预加载半径限制而长期停留在灰色占位框。

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;

use gpui::RenderImage;

use crate::decoder::{self, DecodeError, DecodedImage, Rotation};

/// 默认最大缓存图片张数（当前 + 前后各 1 张，兼顾切图零延迟与低常驻内存）。
pub const DEFAULT_MAX_ENTRIES: usize = 3;
/// 默认最大缓存内存预算（32 MiB，单张 2048px 代理图约 9–12 MiB，切过动图后即刻淘汰释放）。
pub const DEFAULT_MAX_BYTES: usize = 32 * 1024 * 1024;
/// 切图时向前后预加载的张数半径（±1，方向优先）。
pub const PRELOAD_RADIUS: usize = 1;
/// 后台预加载工作线程数（单线程串行预读，避免双线程同时解码大图叠加内存峰值）。
const PRELOAD_WORKERS: usize = 1;
/// 后台预加载跳过超过该文件大小的超大原图（20 MiB），切图时按需解码。
const MAX_PRELOAD_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// 后台缩略图跳过超过该文件大小的超大原图（64 MiB），防止 1.9 GB 级 TIFF 被整文件读爆内存。
const MAX_THUMB_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// 后台预加载与后台缩略图允许解码的最大原图像素数（48 MP）：
/// 常规 4K/8K/45MP 照片照常预读，但 16384×16384 PNG（磁盘仅 3MB、解压 768MB）等高压缩巨图仅在用户主动切到时按需解码。
const MAX_BG_DECODE_PIXELS: u64 = 48_000_000;
/// 缩略图最长边（像素），保证缩略图清晰度与极低内存占用。
pub const THUMBNAIL_MAX_EDGE: u32 = 160;
/// 缩略图滑动加载半径（当前索引前后各 32 张，最多 65 张），避免大目录一次性解码数百张图撑高 CPU/GPU 内存。
pub const THUMBNAIL_WINDOW_RADIUS: usize = 32;
/// 缩略图缓存最多保留的条目数（约 6 MiB CPU + 2 张 1024px GPU 图集页），兼顾前后翻图流畅与极低常驻内存。
const MAX_THUMB_ENTRIES: usize = 96;

/// 缓存复合键：路径与归一化旋转状态（0=0°, 1=90°, 2=180°, 3=270°）。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CacheKey {
    path: PathBuf,
    quarter_turns: u8,
}

impl CacheKey {
    fn new(path: PathBuf, quarter_turns: u8) -> Self {
        Self {
            path,
            quarter_turns: quarter_turns % 4,
        }
    }
}

struct CacheInner {
    entries: HashMap<CacheKey, Arc<DecodedImage>>,
    order: VecDeque<CacheKey>,
    evicted: VecDeque<Arc<DecodedImage>>,
    current_bytes: usize,
    max_entries: usize,
    max_bytes: usize,
}

impl CacheInner {
    fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            evicted: VecDeque::new(),
            current_bytes: 0,
            max_entries: max_entries.max(1),
            max_bytes: max_bytes.max(1),
        }
    }

    fn record_evicted(&mut self, img: Arc<DecodedImage>) {
        if self.evicted.len() >= 256 {
            self.evicted.pop_front();
        }
        self.evicted.push_back(img);
    }

    fn get(&mut self, key: &CacheKey) -> Option<Arc<DecodedImage>> {
        let img = self.entries.get(key)?.clone();
        self.touch(key);
        Some(img)
    }

    fn insert(&mut self, key: CacheKey, img: Arc<DecodedImage>) {
        let bytes = img.estimated_bytes();
        if let Some(old) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old.estimated_bytes());
            self.order.retain(|k| k != &key);
            self.record_evicted(old);
        }

        while self.entries.len() >= self.max_entries
            || (self.current_bytes.saturating_add(bytes) > self.max_bytes
                && !self.entries.is_empty())
        {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.estimated_bytes());
                self.record_evicted(removed);
            }
        }

        self.current_bytes = self.current_bytes.saturating_add(bytes);
        self.order.push_back(key.clone());
        self.entries.insert(key, img);
    }

    fn remove_all_for_path(&mut self, path: &Path) {
        let targets: Vec<CacheKey> = self
            .entries
            .keys()
            .filter(|k| k.path == path)
            .cloned()
            .collect();
        for key in targets {
            if let Some(removed) = self.entries.remove(&key) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.estimated_bytes());
                self.order.retain(|k| k != &key);
                self.record_evicted(removed);
            }
        }
    }

    fn clear(&mut self) {
        for removed in std::mem::take(&mut self.entries).into_values() {
            self.record_evicted(removed);
        }
        self.order.clear();
        self.current_bytes = 0;
    }

    fn trim_oversized_neighbors(&mut self, keep_path: &Path, max_neighbor_bytes: usize) {
        let targets: Vec<CacheKey> = self
            .entries
            .iter()
            .filter(|(k, img)| k.path != keep_path && img.estimated_bytes() > max_neighbor_bytes)
            .map(|(k, _)| k.clone())
            .collect();
        for key in targets {
            if let Some(removed) = self.entries.remove(&key) {
                self.current_bytes = self.current_bytes.saturating_sub(removed.estimated_bytes());
                self.order.retain(|k| k != &key);
                self.record_evicted(removed);
            }
        }
    }

    fn touch(&mut self, key: &CacheKey) {
        self.order.retain(|k| k != key);
        self.order.push_back(key.clone());
    }
}

/// 线程安全的有上限 LRU 解码图片缓存（支持旋转状态隔离与按路径失效）。
#[derive(Clone)]
pub struct ImageCache {
    inner: Arc<Mutex<CacheInner>>,
    has_evicted: Arc<AtomicBool>,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_ENTRIES, DEFAULT_MAX_BYTES)
    }
}

impl ImageCache {
    /// 创建一个指定张数上限和字节上限的 LRU 缓存。
    #[must_use]
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(CacheInner::new(max_entries, max_bytes))),
            has_evicted: Arc::new(AtomicBool::new(false)),
        }
    }

    /// 读取指定路径与旋转状态的缓存图片。
    #[must_use]
    pub fn get_rotated(&self, path: &Path, quarter_turns: u8) -> Option<Arc<DecodedImage>> {
        let key = CacheKey::new(path.to_path_buf(), quarter_turns);
        let Ok(mut guard) = self.inner.lock() else {
            log::error!("图片缓存互斥锁已中毒，跳过读取");
            return None;
        };
        guard.get(&key)
    }

    /// 检查指定路径（原始方向 0°）是否已在缓存中。
    #[must_use]
    pub fn contains_base(&self, path: &Path) -> bool {
        let key = CacheKey::new(path.to_path_buf(), 0);
        let Ok(guard) = self.inner.lock() else {
            return false;
        };
        guard.entries.contains_key(&key)
    }

    /// 零锁检测是否有待释放的被淘汰纹理/缓冲。
    #[must_use]
    pub fn has_evicted(&self) -> bool {
        self.has_evicted.load(Ordering::Acquire)
    }

    /// 取出已被 LRU 淘汰或失效的图片，供 UI 调用 `cx.drop_image` 释放 GPU 图集纹理。
    #[must_use]
    pub fn drain_evicted(&self) -> Vec<Arc<DecodedImage>> {
        let Ok(mut guard) = self.inner.lock() else {
            return Vec::new();
        };
        let drained = guard.evicted.drain(..).collect();
        self.has_evicted.store(false, Ordering::Release);
        drained
    }

    /// 统计 `files` 列表中已缓存（原始方向 0°）的图片数量。
    #[must_use]
    #[cfg(test)]
    pub fn cached_count_for(&self, files: &[PathBuf]) -> usize {
        let Ok(guard) = self.inner.lock() else {
            return 0;
        };
        files
            .iter()
            .filter(|path| {
                let key = CacheKey::new((*path).clone(), 0);
                guard.entries.contains_key(&key)
            })
            .count()
    }

    /// 写入（或更新）指定路径与旋转状态的缓存条目。
    pub fn insert_rotated(&self, path: PathBuf, quarter_turns: u8, img: Arc<DecodedImage>) {
        let key = CacheKey::new(path, quarter_turns);
        let Ok(mut guard) = self.inner.lock() else {
            log::error!("图片缓存互斥锁已中毒，跳过写入");
            return;
        };
        guard.insert(key, img);
        if !guard.evicted.is_empty() {
            self.has_evicted.store(true, Ordering::Release);
        }
    }

    /// 失效并移除指定路径的全部旋转版本（如移入回收站后）。
    pub fn invalidate_path(&self, path: &Path) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        guard.remove_all_for_path(path);
        if !guard.evicted.is_empty() {
            self.has_evicted.store(true, Ordering::Release);
        }
    }

    /// 清空全部缓存条目并记录至待回收纹理队列（用于切换目录或关闭当前会话）。
    pub fn clear(&self) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        guard.clear();
        if !guard.evicted.is_empty() {
            self.has_evicted.store(true, Ordering::Release);
        }
    }

    /// 空闲期回收非当前图且体积超过 `max_neighbor_bytes` 的重型邻近缓存（如动图/切片图），
    /// 避免从大图切回小图后常驻内存居高不下。
    pub fn trim_oversized_neighbors(&self, keep_path: &Path, max_neighbor_bytes: usize) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        guard.trim_oversized_neighbors(keep_path, max_neighbor_bytes);
        if !guard.evicted.is_empty() {
            self.has_evicted.store(true, Ordering::Release);
        }
    }

    /// 同步获取或解码指定路径（原始方向 0°）的图片。
    /// 将后台预解码完成的原方向图片直接写入缓存，供冷启动零延迟命中。
    pub fn insert_decoded(&self, path: PathBuf, decoded: Arc<DecodedImage>) {
        self.insert_rotated(path, 0, decoded);
    }

    pub fn get_or_decode(&self, path: &Path) -> Result<Arc<DecodedImage>, DecodeError> {
        if let Some(cached) = self.get_rotated(path, 0) {
            return Ok(cached);
        }
        let decoded = Arc::new(decoder::decode_file(path)?);
        self.insert_rotated(path.to_path_buf(), 0, Arc::clone(&decoded));
        Ok(decoded)
    }

    /// 从当前图片旋转并写入对应旋转状态缓存（命中已缓存的旋转状态时直接复用）。
    pub fn get_or_rotate(
        &self,
        path: &Path,
        current_img: &DecodedImage,
        target_turns: u8,
        direction: Rotation,
    ) -> Arc<DecodedImage> {
        let normalized = target_turns % 4;
        if let Some(cached) = self.get_rotated(path, normalized) {
            return cached;
        }
        let rotated = Arc::new(current_img.rotated(direction));
        self.insert_rotated(path.to_path_buf(), normalized, Arc::clone(&rotated));
        rotated
    }
}

#[derive(Default)]
struct ThumbnailCacheInner {
    entries: HashMap<PathBuf, Arc<RenderImage>>,
    order: VecDeque<PathBuf>,
    evicted: VecDeque<Arc<RenderImage>>,
    failed: HashSet<PathBuf>,
    failed_order: VecDeque<PathBuf>,
    /// 已处理过（含已淘汰）的路径集合，仅保存路径本身，用于进度统计。
    attempted: HashSet<PathBuf>,
}

impl ThumbnailCacheInner {
    fn record_evicted(&mut self, thumb: Arc<RenderImage>) {
        if self.evicted.len() >= 512 {
            self.evicted.pop_front();
        }
        self.evicted.push_back(thumb);
    }

    fn insert(&mut self, path: PathBuf, thumb: Arc<RenderImage>) {
        if self.failed.remove(&path) {
            self.failed_order.retain(|p| p != &path);
        }
        if let Some(old) = self.entries.remove(&path) {
            self.order.retain(|p| p != &path);
            self.record_evicted(old);
        } else {
            while self.entries.len() >= MAX_THUMB_ENTRIES {
                let Some(oldest) = self.order.pop_front() else {
                    break;
                };
                if let Some(removed) = self.entries.remove(&oldest) {
                    self.record_evicted(removed);
                }
            }
        }
        self.attempted.insert(path.clone());
        self.order.push_back(path.clone());
        self.entries.insert(path, thumb);
    }

    fn mark_failed(&mut self, path: PathBuf) {
        if let Some(removed) = self.entries.remove(&path) {
            self.order.retain(|p| p != &path);
            self.record_evicted(removed);
        }
        self.attempted.insert(path.clone());
        if self.failed.insert(path.clone()) {
            self.failed_order.push_back(path);
            while self.failed.len() > MAX_THUMB_ENTRIES {
                let Some(oldest) = self.failed_order.pop_front() else {
                    break;
                };
                self.failed.remove(&oldest);
            }
        }
    }

    fn remove(&mut self, path: &Path) -> bool {
        let removed_entry = if let Some(removed) = self.entries.remove(path) {
            self.order.retain(|p| p != path);
            self.record_evicted(removed);
            true
        } else {
            false
        };
        let removed_failed = self.failed.remove(path);
        if removed_failed {
            self.failed_order.retain(|p| p != path);
        }
        let removed_attempted = self.attempted.remove(path);
        removed_entry || removed_failed || removed_attempted
    }

    fn clear(&mut self) {
        for removed in std::mem::take(&mut self.entries).into_values() {
            self.record_evicted(removed);
        }
        self.order.clear();
        self.failed.clear();
        self.failed_order.clear();
        self.attempted.clear();
    }

    fn contains(&self, path: &Path) -> bool {
        self.entries.contains_key(path) || self.failed.contains(path)
    }
}

/// 线程安全的轻量缩略图缓存（供底部缩略图栏快速显示整组文件夹图片）。
#[derive(Clone, Default)]
pub struct ThumbnailCache {
    inner: Arc<Mutex<ThumbnailCacheInner>>,
    revision: Arc<AtomicU64>,
    has_evicted: Arc<AtomicBool>,
}

impl ThumbnailCache {
    /// 读取指定路径的缩略图句柄。
    #[must_use]
    pub fn get(&self, path: &Path) -> Option<Arc<RenderImage>> {
        let Ok(guard) = self.inner.lock() else {
            return None;
        };
        guard.entries.get(path).cloned()
    }

    /// 零锁检测是否有被淘汰或失效的缩略图 GPU 纹理等待释放。
    #[must_use]
    pub fn has_evicted(&self) -> bool {
        self.has_evicted.load(Ordering::Acquire)
    }

    /// 取出已淘汰或失效的缩略图句柄，供 UI 调用 `cx.drop_image` 释放 GPU 图集纹理。
    #[must_use]
    pub fn drain_evicted(&self) -> Vec<Arc<RenderImage>> {
        let Ok(mut guard) = self.inner.lock() else {
            return Vec::new();
        };
        let drained = guard.evicted.drain(..).collect();
        self.has_evicted.store(false, Ordering::Release);
        drained
    }

    /// 判断指定路径是否已有缩略图或已标记解码失败（避免重复尝试损坏文件）。
    #[must_use]
    pub fn contains(&self, path: &Path) -> bool {
        let Ok(guard) = self.inner.lock() else {
            return false;
        };
        guard.contains(path)
    }

    /// 写入缩略图并递增版本号，通知 UI 轮询任务刷新画面。
    pub fn insert(&self, path: PathBuf, thumb: Arc<RenderImage>) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        guard.insert(path, thumb);
        if !guard.evicted.is_empty() {
            self.has_evicted.store(true, Ordering::Release);
        }
        self.revision.fetch_add(1, Ordering::Release);
    }

    /// 标记指定路径解码失败并递增版本号，使进度统计将其视为已尝试。
    pub fn mark_failed(&self, path: PathBuf) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        guard.mark_failed(path);
        if !guard.evicted.is_empty() {
            self.has_evicted.store(true, Ordering::Release);
        }
        self.revision.fetch_add(1, Ordering::Release);
    }

    /// 移除指定路径的缩略图与失败标记（如移入回收站后）。
    pub fn invalidate_path(&self, path: &Path) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        if guard.remove(path) {
            if !guard.evicted.is_empty() {
                self.has_evicted.store(true, Ordering::Release);
            }
            self.revision.fetch_add(1, Ordering::Release);
        }
    }

    /// 清空全部缩略图并记录至待回收纹理队列（用于切换目录或关闭当前会话）。
    pub fn clear(&self) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        guard.clear();
        if !guard.evicted.is_empty() {
            self.has_evicted.store(true, Ordering::Release);
        }
        self.revision.fetch_add(1, Ordering::Release);
    }

    /// 判断以 `center` 为中心、`±radius` 邻域内是否存在尚未缓存（且未失败）的缩略图。
    #[must_use]
    pub fn has_missing_in_window(&self, files: &[PathBuf], center: usize, radius: usize) -> bool {
        if files.is_empty() {
            return false;
        }
        let Ok(guard) = self.inner.lock() else {
            return false;
        };
        let anchor = center.min(files.len() - 1);
        let start = anchor.saturating_sub(radius);
        let end = (anchor + radius + 1).min(files.len());
        files[start..end].iter().any(|p| !guard.contains(p))
    }

    /// 统计 `files` 列表中已生成缩略图或已尝试解码（含失败、已淘汰）的图片数量。
    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn loaded_count_for(&self, files: &[PathBuf]) -> usize {
        let Ok(guard) = self.inner.lock() else {
            return 0;
        };
        files
            .iter()
            .filter(|p| guard.contains(p) || guard.attempted.contains(*p))
            .count()
    }

    /// 返回当前缩略图缓存修订号，用于 UI 轻量变更检测。
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
}

/// 生成从 `current_index` 向两侧辐射且受 `THUMBNAIL_WINDOW_RADIUS` 限制的缩略图加载顺序。
#[must_use]
pub fn build_thumbnail_order(files: &[PathBuf], current_index: usize) -> Vec<PathBuf> {
    if files.is_empty() {
        return Vec::new();
    }
    let anchor = current_index.min(files.len() - 1);
    let max_offset = THUMBNAIL_WINDOW_RADIUS.min(files.len().saturating_sub(1));
    let mut order = Vec::with_capacity((max_offset * 2 + 1).min(files.len()));
    order.push(files[anchor].clone());
    for offset in 1..=max_offset {
        if let Some(next) = files.get(anchor + offset) {
            order.push(next.clone());
        }
        if let Some(prev_idx) = anchor.checked_sub(offset)
            && let Some(prev) = files.get(prev_idx)
        {
            order.push(prev.clone());
        }
    }
    order
}

/// 按浏览方向生成邻近预加载顺序：`dir >= 0` 时优先 `+1, +2, -1, -2`，反向时优先 `-1, -2, +1, +2`。
#[must_use]
pub fn build_preload_order(files: &[PathBuf], current_index: usize, dir: i8) -> Vec<PathBuf> {
    if files.len() <= 1 {
        return Vec::new();
    }
    let anchor = current_index.min(files.len() - 1);
    let mut targets = Vec::with_capacity(PRELOAD_RADIUS * 2);
    if dir >= 0 {
        for offset in 1..=PRELOAD_RADIUS {
            if let Some(next) = files.get(anchor + offset) {
                targets.push(next.clone());
            }
        }
        for offset in 1..=PRELOAD_RADIUS {
            if let Some(prev_idx) = anchor.checked_sub(offset)
                && let Some(prev) = files.get(prev_idx)
            {
                targets.push(prev.clone());
            }
        }
    } else {
        for offset in 1..=PRELOAD_RADIUS {
            if let Some(prev_idx) = anchor.checked_sub(offset)
                && let Some(prev) = files.get(prev_idx)
            {
                targets.push(prev.clone());
            }
        }
        for offset in 1..=PRELOAD_RADIUS {
            if let Some(next) = files.get(anchor + offset) {
                targets.push(next.clone());
            }
        }
    }
    targets
}

struct PreloadQueue {
    queue: VecDeque<PathBuf>,
    in_flight: HashSet<PathBuf>,
    generation: u64,
    closed: bool,
}

/// 后台多核并行预加载器：支持方向优先队列、去重与切图即取消旧批次。
pub struct Preloader {
    state: Arc<(Mutex<PreloadQueue>, Condvar)>,
    _workers: Vec<thread::JoinHandle<()>>,
}

impl Drop for Preloader {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.closed = true;
            guard.queue.clear();
            cvar.notify_all();
        }
    }
}

impl Preloader {
    /// 启动多核后台预加载工作线程池。
    #[must_use]
    pub fn new(cache: ImageCache) -> Self {
        let state = Arc::new((
            Mutex::new(PreloadQueue {
                queue: VecDeque::new(),
                in_flight: HashSet::new(),
                generation: 0,
                closed: false,
            }),
            Condvar::new(),
        ));

        let mut workers = Vec::with_capacity(PRELOAD_WORKERS);
        for idx in 0..PRELOAD_WORKERS {
            let shared = Arc::clone(&state);
            let cache_clone = cache.clone();
            if let Ok(handle) = thread::Builder::new()
                .name(format!("viewrs-preloader-{idx}"))
                .spawn(move || {
                    loop {
                        let (path, job_gen) = {
                            let (lock, cvar) = &*shared;
                            let Ok(mut guard) = lock.lock() else {
                                break;
                            };
                            loop {
                                if guard.closed {
                                    return;
                                }
                                if let Some(next) = guard.queue.pop_front() {
                                    if cache_clone.contains_base(&next)
                                        || guard.in_flight.contains(&next)
                                    {
                                        continue;
                                    }
                                    guard.in_flight.insert(next.clone());
                                    break (next, guard.generation);
                                }
                                guard = match cvar.wait(guard) {
                                    Ok(g) => g,
                                    Err(_) => return,
                                };
                            }
                        };

                        let skip_large = std::fs::metadata(&path)
                            .is_ok_and(|m| m.len() > MAX_PRELOAD_FILE_BYTES)
                            || decoder::exceeds_background_pixel_budget(
                                &path,
                                MAX_BG_DECODE_PIXELS,
                            );
                        if !skip_large {
                            match decoder::decode_file(&path) {
                                Ok(img) => {
                                    let (lock, _) = &*shared;
                                    let still_relevant = lock
                                        .lock()
                                        .map(|g| g.generation == job_gen)
                                        .unwrap_or(false);
                                    if still_relevant {
                                        cache_clone.insert_rotated(path.clone(), 0, Arc::new(img));
                                    }
                                }
                                Err(err) => {
                                    log::debug!("后台预加载跳过 {}: {err}", path.display());
                                }
                            }
                        }

                        let (lock, _) = &*shared;
                        if let Ok(mut guard) = lock.lock() {
                            guard.in_flight.remove(&path);
                        }
                    }
                })
            {
                workers.push(handle);
            }
        }

        Self {
            state,
            _workers: workers,
        }
    }

    /// 按浏览方向立即调度邻近图片后台并行预加载（自动取消未开始的旧批次）。
    pub fn schedule_around_dir(&self, files: &[PathBuf], current_index: usize, dir: i8) {
        let targets = build_preload_order(files, current_index, dir);
        let (lock, cvar) = &*self.state;
        let Ok(mut guard) = lock.lock() else {
            return;
        };
        guard.generation = guard.generation.wrapping_add(1);
        guard.queue.clear();
        for path in targets {
            guard.queue.push_back(path);
        }
        if !guard.queue.is_empty() {
            cvar.notify_all();
        }
    }
}

/// 后台缩略图加载队列：从当前索引出发，尽快补齐当前文件夹内的全部缩略图。
pub struct ThumbnailLoader {
    tx: mpsc::Sender<Vec<PathBuf>>,
    _worker: Option<thread::JoinHandle<()>>,
}

impl ThumbnailLoader {
    /// 启动后台缩略图解码线程。
    #[must_use]
    pub fn new(thumbs: ThumbnailCache, full_cache: ImageCache) -> Self {
        let (tx, rx) = mpsc::channel::<Vec<PathBuf>>();
        let handle = thread::Builder::new()
            .name("viewrs-thumbnails".to_owned())
            .spawn(move || {
                while let Ok(batch) = rx.recv() {
                    let mut queue: VecDeque<PathBuf> = batch.into();
                    loop {
                        // 每处理一张前都检查是否有更新批次，有则立即放弃旧目录剩余工作。
                        while let Ok(newer) = rx.try_recv() {
                            queue = newer.into();
                        }
                        let Some(path) = queue.pop_front() else {
                            break;
                        };
                        if thumbs.contains(&path) {
                            continue;
                        }
                        if let Some(cached) = full_cache.get_rotated(&path, 0) {
                            let thumb = decoder::thumbnail_from_render_image(
                                &cached.render_image,
                                cached.width,
                                cached.height,
                                THUMBNAIL_MAX_EDGE,
                            );
                            thumbs.insert(path, thumb);
                            continue;
                        }
                        let skip_large = std::fs::metadata(&path)
                            .is_ok_and(|m| m.len() > MAX_THUMB_FILE_BYTES)
                            || decoder::exceeds_background_pixel_budget(
                                &path,
                                MAX_BG_DECODE_PIXELS,
                            );
                        if skip_large {
                            log::debug!("后台缩略图跳过超大文件 {}", path.display());
                            continue;
                        }
                        match decoder::decode_thumbnail_file(&path, THUMBNAIL_MAX_EDGE) {
                            Ok(thumb) => thumbs.insert(path, thumb),
                            Err(err) => {
                                log::debug!("后台缩略图跳过 {}: {err}", path.display());
                                thumbs.mark_failed(path);
                            }
                        }
                    }
                }
            })
            .ok();

        Self {
            tx,
            _worker: handle,
        }
    }

    /// 按从 `current_index` 向两侧辐射的优先级调度文件夹内全部图片缩略图解码。
    pub fn schedule(&self, files: &[PathBuf], current_index: usize) {
        let order = build_thumbnail_order(files, current_index);
        if !order.is_empty() {
            let _ = self.tx.send(order);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    fn dummy_image(w: u32, h: u32) -> Arc<DecodedImage> {
        let rgba = RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
        Arc::new(DecodedImage::from_rgba(rgba, "PNG".to_owned()))
    }

    #[test]
    fn evicts_least_recently_used_entry() {
        let cache = ImageCache::new(2, 1024 * 1024);
        let p1 = PathBuf::from("a.png");
        let p2 = PathBuf::from("b.png");
        let p3 = PathBuf::from("c.png");

        cache.insert_rotated(p1.clone(), 0, dummy_image(2, 2));
        cache.insert_rotated(p2.clone(), 0, dummy_image(2, 2));
        assert!(cache.get_rotated(&p1, 0).is_some());
        cache.insert_rotated(p3.clone(), 0, dummy_image(2, 2));

        assert!(cache.contains_base(&p1));
        assert!(!cache.contains_base(&p2));
        assert!(cache.contains_base(&p3));
    }

    #[test]
    fn thumbnail_cache_tracks_evicted_and_invalidated_textures() {
        let thumbs = ThumbnailCache::default();
        let p = PathBuf::from("thumb_evict.png");
        let t1 = dummy_image(2, 2).render_image.clone();
        let t2 = dummy_image(2, 2).render_image.clone();

        thumbs.insert(p.clone(), t1);
        assert!(!thumbs.has_evicted());

        // 覆盖同路径缩略图应把旧纹理记入待释放队列，供 UI 调用 `cx.drop_image`。
        thumbs.insert(p.clone(), t2);
        assert!(thumbs.has_evicted());
        assert_eq!(thumbs.drain_evicted().len(), 1);
        assert!(!thumbs.has_evicted());

        // 失效路径同样应归还 GPU 纹理句柄。
        thumbs.invalidate_path(&p);
        assert!(thumbs.has_evicted());
        assert_eq!(thumbs.drain_evicted().len(), 1);
    }

    #[test]
    fn tracks_and_invalidates_rotation_variants() {
        let cache = ImageCache::new(4, 1024 * 1024);
        let p = PathBuf::from("photo.png");

        cache.insert_rotated(p.clone(), 0, dummy_image(4, 2));
        cache.insert_rotated(p.clone(), 1, dummy_image(2, 4));
        assert_eq!(
            cache.get_rotated(&p, 0).map(|i| (i.width, i.height)),
            Some((4, 2))
        );
        assert_eq!(
            cache.get_rotated(&p, 1).map(|i| (i.width, i.height)),
            Some((2, 4))
        );

        cache.invalidate_path(&p);
        assert!(cache.get_rotated(&p, 0).is_none());
        assert!(cache.get_rotated(&p, 1).is_none());
    }

    #[test]
    fn counts_cached_files_for_progress() {
        let cache = ImageCache::new(4, 1024 * 1024);
        let list = vec![
            PathBuf::from("1.png"),
            PathBuf::from("2.png"),
            PathBuf::from("3.png"),
        ];
        cache.insert_rotated(list[0].clone(), 0, dummy_image(2, 2));
        cache.insert_rotated(list[2].clone(), 0, dummy_image(2, 2));
        assert_eq!(cache.cached_count_for(&list), 2);
    }

    #[test]
    fn orders_thumbnails_outward_from_current_index() {
        let files = vec![
            PathBuf::from("0.png"),
            PathBuf::from("1.png"),
            PathBuf::from("2.png"),
            PathBuf::from("3.png"),
        ];
        let order = build_thumbnail_order(&files, 0);
        assert_eq!(order, files);

        let from_mid = build_thumbnail_order(&files, 1);
        assert_eq!(
            from_mid,
            vec![
                PathBuf::from("1.png"),
                PathBuf::from("2.png"),
                PathBuf::from("0.png"),
                PathBuf::from("3.png"),
            ]
        );
    }

    #[test]
    fn thumbnail_cache_tracks_revision_and_invalidation() {
        let thumbs = ThumbnailCache::default();
        let p = PathBuf::from("thumb.png");
        let img = dummy_image(4, 4);
        assert_eq!(thumbs.revision(), 0);
        thumbs.insert(p.clone(), Arc::clone(&img.render_image));
        assert_eq!(thumbs.revision(), 1);
        assert!(thumbs.contains(&p));
        assert_eq!(thumbs.loaded_count_for(std::slice::from_ref(&p)), 1);
        thumbs.invalidate_path(&p);
        assert_eq!(thumbs.revision(), 2);
        assert!(!thumbs.contains(&p));
    }

    #[test]
    fn failed_thumbnail_counts_as_done_for_progress() {
        let thumbs = ThumbnailCache::default();
        let broken = PathBuf::from("broken.png");
        let files = vec![broken.clone()];
        assert_eq!(thumbs.loaded_count_for(&files), 0);
        assert!(!thumbs.contains(&broken));

        thumbs.mark_failed(broken.clone());
        assert_eq!(thumbs.revision(), 1);
        assert!(thumbs.contains(&broken));
        assert!(thumbs.get(&broken).is_none());
        assert_eq!(thumbs.loaded_count_for(&files), 1);

        thumbs.invalidate_path(&broken);
        assert_eq!(thumbs.revision(), 2);
        assert!(!thumbs.contains(&broken));
        assert_eq!(thumbs.loaded_count_for(&files), 0);
    }

    #[test]
    fn thumbnail_cache_respects_entry_cap() {
        let thumbs = ThumbnailCache::default();
        let img = dummy_image(2, 2);
        let total = MAX_THUMB_ENTRIES + 16;
        let files: Vec<PathBuf> = (0..total)
            .map(|i| PathBuf::from(format!("{i}.png")))
            .collect();
        for path in &files {
            thumbs.insert(path.clone(), Arc::clone(&img.render_image));
        }
        assert_eq!(
            thumbs.loaded_count_for(&files),
            total,
            "attempted tracking must cover evicted entries so progress polling terminates"
        );
        assert!(!thumbs.contains(&files[0]));
        assert!(thumbs.get(&files[0]).is_none());
        assert!(thumbs.contains(&files[total - 1]));
    }

    #[test]
    fn preload_order_prioritizes_navigation_direction() {
        let files: Vec<PathBuf> = (0..6).map(|i| PathBuf::from(format!("{i}.jpg"))).collect();
        assert_eq!(
            build_preload_order(&files, 2, 1),
            vec![PathBuf::from("3.jpg"), PathBuf::from("1.jpg")]
        );
        assert_eq!(
            build_preload_order(&files, 2, -1),
            vec![PathBuf::from("1.jpg"), PathBuf::from("3.jpg")]
        );
    }

    #[test]
    fn thumbnail_order_caps_to_sliding_window_and_clear_reclaims_textures() {
        let files: Vec<PathBuf> = (0..200)
            .map(|i| PathBuf::from(format!("img_{i:03}.jpg")))
            .collect();
        let order = build_thumbnail_order(&files, 100);
        assert_eq!(order.len(), THUMBNAIL_WINDOW_RADIUS * 2 + 1);
        assert_eq!(order[0], PathBuf::from("img_100.jpg"));

        let cache = ImageCache::new(4, 16 * 1024 * 1024);
        cache.insert_rotated(PathBuf::from("big.png"), 0, dummy_image(1024, 1024));
        cache.insert_rotated(PathBuf::from("small.png"), 0, dummy_image(16, 16));
        cache.trim_oversized_neighbors(Path::new("small.png"), 1024 * 1024);
        assert!(!cache.contains_base(Path::new("big.png")));
        assert!(cache.contains_base(Path::new("small.png")));
        assert_eq!(cache.drain_evicted().len(), 1);

        cache.clear();
        assert_eq!(cache.drain_evicted().len(), 1);

        let thumbs = ThumbnailCache::default();
        let img = dummy_image(4, 4);
        thumbs.insert(files[0].clone(), Arc::clone(&img.render_image));
        assert!(thumbs.has_missing_in_window(&files, 0, 2));
        thumbs.clear();
        assert_eq!(thumbs.drain_evicted().len(), 1);
    }
}
