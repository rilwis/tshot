#include <stddef.h>
#include <stdint.h>

/// Nén ảnh RGBX sang WebP. Trả về số byte (0 nếu lỗi); giải phóng *out bằng tshot_webp_free.
size_t tshot_webp(const uint8_t *rgbx, int width, int height, int stride,
                  float quality, int lossless, uint8_t **out);
void tshot_webp_free(uint8_t *data);
