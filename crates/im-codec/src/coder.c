// Makes H.264 out of pictures with Cisco's OpenH264, which the caller has loaded.

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "../openh264/codec_api.h"

typedef struct ImCoder {
    ISVCEncoder *encoder;
    void (*destroy)(ISVCEncoder *);
    int width;
    int height;
    uint8_t *bytes;
    size_t room;
} ImCoder;

void im_coder_close(ImCoder *coder)
{
    if (!coder)
        return;
    if (coder->encoder) {
        (*coder->encoder)->Uninitialize(coder->encoder);
        coder->destroy(coder->encoder);
    }
    free(coder->bytes);
    free(coder);
}

// The two functions are `WelsCreateSVCEncoder` and `WelsDestroySVCEncoder` of the version in `openh264/`.
ImCoder *im_coder_open(int (*create)(ISVCEncoder **), void (*destroy)(ISVCEncoder *), int width, int height,
                       float pictures_per_second, int bits_per_second)
{
    ImCoder *coder = calloc(1, sizeof *coder);
    if (!coder)
        return NULL;
    coder->destroy = destroy;
    coder->width = width;
    coder->height = height;
    if (create(&coder->encoder) != 0 || !coder->encoder)
        goto failed;
    // It writes to the terminal otherwise.
    int level = WELS_LOG_QUIET;
    (*coder->encoder)->SetOption(coder->encoder, ENCODER_OPTION_TRACE_LEVEL, &level);

    SEncParamExt options;
    if ((*coder->encoder)->GetDefaultParams(coder->encoder, &options) != 0)
        goto failed;
    options.iUsageType = CAMERA_VIDEO_REAL_TIME;
    options.iPicWidth = width;
    options.iPicHeight = height;
    options.fMaxFrameRate = pictures_per_second;
    options.iTargetBitrate = bits_per_second;
    options.iMaxBitrate = UNSPECIFIED_BIT_RATE;
    options.iRCMode = RC_BITRATE_MODE;
    options.bEnableFrameSkip = true;
    options.iComplexityMode = LOW_COMPLEXITY;
    options.iMultipleThreadIdc = 1;
    // Whole pictures are only made when they are asked for, because each of them costs as much as many others.
    options.uiIntraPeriod = 0;
    options.bEnableSceneChangeDetect = false;
    options.iEntropyCodingModeFlag = 0;
    options.eSpsPpsIdStrategy = CONSTANT_ID;
    options.iTemporalLayerNum = 1;
    options.iSpatialLayerNum = 1;
    options.sSpatialLayers[0].iVideoWidth = width;
    options.sSpatialLayers[0].iVideoHeight = height;
    options.sSpatialLayers[0].fFrameRate = pictures_per_second;
    options.sSpatialLayers[0].iSpatialBitrate = bits_per_second;
    options.sSpatialLayers[0].iMaxSpatialBitrate = UNSPECIFIED_BIT_RATE;
    options.sSpatialLayers[0].uiProfileIdc = PRO_BASELINE;
    options.sSpatialLayers[0].sSliceArgument.uiSliceMode = SM_SINGLE_SLICE;
    if ((*coder->encoder)->InitializeExt(coder->encoder, &options) != 0)
        goto failed;
    int format = videoFormatI420;
    if ((*coder->encoder)->SetOption(coder->encoder, ENCODER_OPTION_DATAFORMAT, &format) != 0)
        goto failed;
    return coder;

failed:
    im_coder_close(coder);
    return NULL;
}

void im_coder_limit(ImCoder *coder, int bits_per_second)
{
    SBitrateInfo rate = {.iLayer = SPATIAL_LAYER_ALL, .iBitrate = bits_per_second};
    (*coder->encoder)->SetOption(coder->encoder, ENCODER_OPTION_BITRATE, &rate);
}

// `i420` has all of the brightness and then both colours at half the size, without gaps. Returns how many bytes there
// are at `*bytes` until the next call, 0 if the picture was left out to keep to the limit, and -1 after a failure.
int64_t im_coder_make(ImCoder *coder, const uint8_t *i420, int64_t ms, int whole, const uint8_t **bytes, int *is_whole)
{
    const int width = coder->width, height = coder->height;
    SSourcePicture picture;
    memset(&picture, 0, sizeof picture);
    picture.iColorFormat = videoFormatI420;
    picture.iPicWidth = width;
    picture.iPicHeight = height;
    picture.iStride[0] = width;
    picture.iStride[1] = picture.iStride[2] = width / 2;
    // It only reads them.
    picture.pData[0] = (unsigned char *)i420;
    picture.pData[1] = picture.pData[0] + (size_t)width * height;
    picture.pData[2] = picture.pData[1] + (size_t)(width / 2) * (height / 2);
    picture.uiTimeStamp = ms;
    if (whole && (*coder->encoder)->ForceIntraFrame(coder->encoder, true) != 0)
        return -1;
    SFrameBSInfo made;
    memset(&made, 0, sizeof made);
    if ((*coder->encoder)->EncodeFrame(coder->encoder, &picture, &made) != cmResultSuccess)
        return -1;
    if (made.eFrameType == videoFrameTypeSkip || made.eFrameType == videoFrameTypeInvalid)
        return 0;
    size_t size = 0;
    for (int layer = 0; layer < made.iLayerNum; ++layer) {
        const SLayerBSInfo *part = &made.sLayerInfo[layer];
        size_t length = 0;
        for (int nal = 0; nal < part->iNalCount; ++nal)
            length += (size_t)part->pNalLengthInByte[nal];
        if (size + length > coder->room) {
            uint8_t *larger = realloc(coder->bytes, size + length);
            if (!larger)
                return -1;
            coder->bytes = larger;
            coder->room = size + length;
        }
        memcpy(coder->bytes + size, part->pBsBuf, length);
        size += length;
    }
    *bytes = coder->bytes;
    *is_whole = made.eFrameType == videoFrameTypeIDR;
    return (int64_t)size;
}
