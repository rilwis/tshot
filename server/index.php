<?php
/*
 * Nhận ảnh từ TShot, trả về link, xóa sau 7 ngày. Cần PHP 8 có pdo_sqlite.
 *
 * Cài đặt:
 *   1. Chép mọi thứ trong thư mục này, kể cả các file ẩn, vào thư mục gốc của tên miền. PHP phải ghi được vào
 *      thư mục i (nơi chứa ảnh) và vào thư mục cha của thư mục gốc (nơi đặt tshot.sqlite, để web không đọc được).
 *   2. Đặt cron chạy mỗi giờ:  0 * * * * php /đường/dẫn/tới/index.php
 *
 * Gỡ một ảnh bị báo cáo và chặn IP đã gửi nó:  php index.php ban k7Qm2xVb9RtL4w.webp
 */
declare(strict_types=1);

const SITE = 'https://tshot.link'; // đổi cùng lúc với mac/Sources/Upload.swift và win/src/upload.rs
const EMAIL = 'abuse@tshot.link';
const KEEP = 7 * 86400;
const MAX_FILE = 10 << 20;
const MAX_TOTAL = 5 << 30;
const PER_HOUR = 30;
const PER_DAY = 100;
const BYTES_PER_DAY = 100 << 20; // để một người không làm đầy được MAX_TOTAL
const DATA = __DIR__ . '/../tshot.sqlite';
const IMAGES = __DIR__ . '/i';
// https://www.cloudflare.com/ips
const CLOUDFLARE = [
    '173.245.48.0/20', '103.21.244.0/22', '103.22.200.0/22', '103.31.4.0/22', '141.101.64.0/18',
    '108.162.192.0/18', '190.93.240.0/20', '188.114.96.0/20', '197.234.240.0/22', '198.41.128.0/17',
    '162.158.0.0/15', '104.16.0.0/13', '104.24.0.0/14', '172.64.0.0/13', '131.0.72.0/22',
    '2400:cb00::/32', '2606:4700::/32', '2803:f800::/32', '2405:b500::/32', '2405:8100::/32',
    '2a06:98c0::/29', '2c0f:f248::/32',
];
const TYPES = [IMAGETYPE_PNG => 'png', IMAGETYPE_JPEG => 'jpg', IMAGETYPE_WEBP => 'webp'];

function db(): PDO
{
    $db = new PDO('sqlite:' . DATA, null, null, [PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION, PDO::ATTR_TIMEOUT => 10]);
    $db->exec('CREATE TABLE IF NOT EXISTS uploads (name TEXT PRIMARY KEY, ip TEXT, at INTEGER, size INTEGER);
               CREATE INDEX IF NOT EXISTS by_ip ON uploads (ip, at);
               CREATE TABLE IF NOT EXISTS banned (ip TEXT PRIMARY KEY)');
    return $db;
}

function value(PDO $db, string $sql, array $args = []): int
{
    $query = $db->prepare($sql);
    $query->execute($args);
    return (int) $query->fetchColumn();
}

function reply(int $status, string $text): never
{
    http_response_code($status);
    header('Content-Type: text/plain; charset=utf-8');
    exit($text);
}

function in_range(string $raw, string $range): bool
{
    [$base, $bits] = explode('/', $range);
    $base = inet_pton($base);
    if (strlen($base) !== strlen($raw)) return false;
    $mask = str_pad(str_repeat("\xff", $bits >> 3) . chr(0xff00 >> ($bits & 7) & 0xff), strlen($raw), "\0");
    return ($raw & $mask) === ($base & $mask);
}

/**
 * IP của người gửi. Chỉ tin CF-Connecting-IP khi yêu cầu thật sự đến từ Cloudflare: gửi thẳng tới host thì ai cũng tự điền được.
 * Một nhà mạng cấp cả dải /64 cho mỗi khách IPv6, nên tính cả dải là một.
 */
function ip(): string
{
    $raw = inet_pton($_SERVER['REMOTE_ADDR']);
    foreach (CLOUDFLARE as $range) {
        if (!in_range($raw, $range)) continue;
        $raw = @inet_pton($_SERVER['HTTP_CF_CONNECTING_IP'] ?? '') ?: reply(400, 'Unknown address.');
        break;
    }
    return strlen($raw) === 16 ? inet_ntop(substr($raw, 0, 8) . str_repeat("\0", 8)) : inet_ntop($raw);
}

/** Ảnh phải kết thúc đúng ở cuối file, để không ai nối thêm file khác vào sau ảnh rồi dùng host làm chỗ chứa. */
function is_whole(string $data, int $type): bool
{
    $size = strlen($data);
    if ($type === IMAGETYPE_JPEG) return str_ends_with($data, "\xff\xd9");
    if ($type === IMAGETYPE_WEBP) return unpack('V', $data, 4)[1] + 8 === $size;
    for ($at = 8; $at + 12 <= $size; $at += $length + 12) {
        $length = unpack('N', $data, $at)[1];
        if (substr($data, $at + 4, 4) === 'IEND') return $at + $length + 12 === $size;
    }
    return false;
}

function upload(): never
{
    // Trang web khác không thể mượn trình duyệt của khách để gửi ảnh: kiểu image/* bị CORS chặn.
    if (!str_starts_with($_SERVER['CONTENT_TYPE'] ?? '', 'image/')) reply(415, 'Only PNG, JPEG and WebP images are accepted.');
    if ((int) ($_SERVER['CONTENT_LENGTH'] ?? 0) > MAX_FILE) reply(413, 'The image is larger than 10 MB.');
    $data = file_get_contents('php://input', length: MAX_FILE + 1);
    if (strlen($data) > MAX_FILE) reply(413, 'The image is larger than 10 MB.');
    $format = @getimagesizefromstring($data)[2] ?? 0;
    $type = TYPES[$format] ?? reply(415, 'Only PNG, JPEG and WebP images are accepted.');
    if (!is_whole($data, $format)) reply(415, 'The image is damaged.');

    $ip = ip();
    $now = time();
    $db = db();
    $db->exec('BEGIN IMMEDIATE'); // hai ảnh gửi cùng lúc không cùng lọt qua giới hạn
    if (value($db, 'SELECT COUNT(*) FROM banned WHERE ip = ?', [$ip])) reply(403, 'Uploads from your network are blocked.');
    if (value($db, 'SELECT COUNT(*) FROM uploads WHERE ip = ? AND at > ?', [$ip, $now - 3600]) >= PER_HOUR
        || value($db, 'SELECT COUNT(*) FROM uploads WHERE ip = ? AND at > ?', [$ip, $now - 86400]) >= PER_DAY
        || value($db, 'SELECT SUM(size) FROM uploads WHERE ip = ? AND at > ?', [$ip, $now - 86400]) + strlen($data) > BYTES_PER_DAY) {
        reply(429, 'Too many uploads. Try again later.');
    }
    if (value($db, 'SELECT SUM(size) FROM uploads') + strlen($data) > MAX_TOTAL) reply(507, 'The server is full. Try again later.');

    $letters = 'abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789';
    for ($name = ''; strlen($name) < 14;) $name .= $letters[random_int(0, strlen($letters) - 1)];
    $name .= ".$type";
    if (file_put_contents(IMAGES . "/$name", $data) !== strlen($data)) {
        @unlink(IMAGES . "/$name");
        reply(500, 'The server could not store the image.');
    }
    $db->prepare('INSERT INTO uploads VALUES (?, ?, ?, ?)')->execute([$name, $ip, $now, strlen($data)]);
    $db->exec('COMMIT');
    reply(201, SITE . "/i/$name");
}

/** Chạy từ cron hoặc dòng lệnh. */
function manage(array $args): void
{
    $db = db();
    if (($args[1] ?? '') === 'ban') {
        $name = basename($args[2] ?? '');
        $query = $db->prepare('SELECT ip FROM uploads WHERE name = ?');
        $query->execute([$name]);
        $ip = $query->fetchColumn();
        if ($ip === false) exit("Không có ảnh $name\n");
        $db->prepare('INSERT OR IGNORE INTO banned VALUES (?)')->execute([$ip]);
        $names = [$name];
        echo "Đã xóa $name và chặn $ip\nCloudflare còn giữ bản sao: vào Caching > Purge Cache > Custom, xóa " . SITE . "/i/$name\n";
    } else {
        $query = $db->prepare('SELECT name FROM uploads WHERE at <= ?');
        $query->execute([time() - KEEP]);
        $names = $query->fetchAll(PDO::FETCH_COLUMN);
        // Ảnh đã ghi ra đĩa nhưng chưa kịp vào cơ sở dữ liệu, ví dụ vì đĩa đầy.
        foreach (glob(IMAGES . '/*.*') as $file) {
            if (filemtime($file) <= time() - KEEP - 3600) unlink($file);
        }
    }
    foreach ($names as $name) {
        $file = IMAGES . "/$name";
        if (!is_file($file) || unlink($file)) $db->prepare('DELETE FROM uploads WHERE name = ?')->execute([$name]);
    }
}

if (PHP_SAPI === 'cli') {
    manage($argv);
    exit;
}
// Đứng trước phần nhận ảnh: giới hạn tần suất trên Cloudflare chỉ tính đường dẫn /.
if (parse_url($_SERVER['REQUEST_URI'], PHP_URL_PATH) !== '/') reply(404, 'This image does not exist or has expired.');
if ($_SERVER['REQUEST_METHOD'] === 'POST') {
    try {
        upload();
    } catch (Throwable $e) {
        error_log((string) $e);
        reply(500, 'The server could not store the image.');
    }
}
?>
<!DOCTYPE html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>TShot</title>
<style>body { font: 17px/1.5 system-ui; max-width: 34em; margin: 15vh auto; padding: 0 1em }</style>
<h1>TShot</h1>
<p>Screenshots shared with <a href="https://rilwis.com/projects/tshot/">TShot</a>, a tiny screenshot tool for macOS and Windows. Anyone who has a link can see the image. Every image is deleted after 7 days.</p>
<p>The sender's IP address is kept with the image to stop abuse, and is deleted with it, unless the address is blocked for abuse.</p>
<p>To report an image, send its link to <a href="mailto:<?= EMAIL ?>"><?= EMAIL ?></a>.</p>
