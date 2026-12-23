#include "webp.h"
#include <webp/encode.h>

size_t tshot_webp(const uint8_t *rgbx, int width, int height, int stride,
                  float quality, int lossless, uint8_t **out) {
    WebPConfig config;
    WebPPicture pic;
    WebPMemoryWriter writer;
    *out = NULL;
    if (!WebPConfigInit(&config) || !WebPPictureInit(&pic)) return 0;

    config.quality = quality;
    config.lossless = lossless;
    config.use_sharp_yuv = 1; // giữ nét chữ và viền màu đỏ
    config.thread_level = 1;

    pic.width = width;
    pic.height = height;
    pic.use_argb = 1;
    WebPMemoryWriterInit(&writer);
    pic.writer = WebPMemoryWrite;
    pic.custom_ptr = &writer;

    int ok = WebPPictureImportRGBX(&pic, rgbx, stride) && WebPEncode(&config, &pic);
    WebPPictureFree(&pic);
    if (!ok) {
        WebPMemoryWriterClear(&writer);
        return 0;
    }
    *out = writer.mem;
    return writer.size;
}

void tshot_webp_free(uint8_t *data) { WebPFree(data); }
