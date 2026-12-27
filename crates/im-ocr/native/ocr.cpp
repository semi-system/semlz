#include "ocr.h"

#include <leptonica/allheaders.h>
#include <tesseract/baseapi.h>
#include <tesseract/ocrclass.h>

#include <memory>
#include <string>
#include <vector>

#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#elif defined(__APPLE__)
#include <pthread/qos.h>
#else
#include <sys/resource.h>
#endif

struct ocr_reader {
    tesseract::TessBaseAPI tesseract;
    std::vector<ocr_word> words;
    std::vector<std::unique_ptr<char[]>> texts;
};

namespace {

struct Freed {
    void operator()(PIX *picture) const { pixDestroy(&picture); }
};
using Picture = std::unique_ptr<PIX, Freed>;

struct Stop {
    ocr_stop ask;
    void *context;
};

bool wantsToStop(void *stop, int)
{
    const auto *wish = static_cast<const Stop *>(stop);
    return wish->ask(wish->context) != 0;
}

// Tesseract expects dark letters on something light.
Picture prepared(const uint8_t *grey, int32_t width, int32_t height)
{
    Picture picture(pixCreateNoInit(width, height, 8));
    if (!picture)
        return nullptr;
    l_uint32 *data = pixGetData(picture.get());
    const auto perLine = static_cast<size_t>(pixGetWpl(picture.get()));
    uint64_t sum = 0;
    for (size_t y = 0; y < static_cast<size_t>(height); ++y) {
        const uint8_t *from = grey + y * static_cast<size_t>(width);
        l_uint32 *line = data + y * perLine;
        for (int32_t x = 0; x < width; ++x) {
            SET_DATA_BYTE(line, x, from[x]);
            sum += from[x];
        }
    }
    if (sum / (static_cast<uint64_t>(width) * static_cast<uint64_t>(height)) < 128)
        pixInvert(picture.get(), picture.get());
    return picture;
}

} // namespace

int ocr_interface(void) { return OCR_INTERFACE; }

void ocr_give_way(void)
{
#if defined(_WIN32)
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
#elif defined(__APPLE__)
    pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
#else
    // Of this thread alone, although it is called after the process.
    setpriority(PRIO_PROCESS, 0, 10);
#endif
}

ocr_reader *ocr_new(const uint8_t *data, size_t size, const char *language)
{
    try {
        if (!data || !language || size > INT32_MAX)
            return nullptr;
        // Otherwise both write about every picture to the output of the program.
        setMsgSeverity(L_SEVERITY_NONE);
        auto reader = std::make_unique<ocr_reader>();
        const std::vector<std::string> names{"debug_file"};
#ifdef _WIN32
        const std::vector<std::string> values{"nul"};
#else
        const std::vector<std::string> values{"/dev/null"};
#endif
        const int failed = reader->tesseract.Init(reinterpret_cast<const char *>(data), static_cast<int>(size), language,
                                                  tesseract::OEM_LSTM_ONLY, nullptr, 0, &names, &values, false, nullptr);
        if (failed)
            return nullptr;
        reader->tesseract.SetPageSegMode(tesseract::PSM_AUTO);
        return reader.release();
    } catch (...) {
        return nullptr;
    }
}

int ocr_read(ocr_reader *reader, const uint8_t *grey, int32_t width, int32_t height, ocr_stop stop, void *context,
             const ocr_word **words, size_t *count)
{
    if (!reader || !grey || !stop || !words || !count)
        return 2;
    *words = nullptr;
    *count = 0;
    // Tesseract counts in 16 bits.
    if (width < 1 || height < 1 || width > INT16_MAX || height > INT16_MAX)
        return 2;
    try {
        reader->words.clear();
        reader->texts.clear();
        const Picture picture = prepared(grey, width, height);
        if (!picture)
            return 2;
        tesseract::TessBaseAPI &tesseract = reader->tesseract;
        tesseract.SetImage(picture.get());
        // Of a screen. It only matters for what counts as too small or too large.
        tesseract.SetSourceResolution(96);
        Stop wish{stop, context};
        tesseract::ETEXT_DESC monitor;
        monitor.cancel = wantsToStop;
        monitor.cancel_this = &wish;
        const int failed = tesseract.Recognize(&monitor);
        if (stop(context)) {
            tesseract.Clear();
            return 1;
        }
        if (failed) {
            tesseract.Clear();
            return 2;
        }
        const std::unique_ptr<tesseract::ResultIterator> at(tesseract.GetIterator());
        constexpr auto Word = tesseract::RIL_WORD;
        constexpr auto Line = tesseract::RIL_TEXTLINE;
        int32_t line = 0;
        if (at) {
            do {
                if (at->Empty(Word))
                    continue;
                std::unique_ptr<char[]> text(at->GetUTF8Text(Word));
                int left = 0, top = 0, right = 0, bottom = 0;
                if (text && at->BoundingBox(Word, &left, &top, &right, &bottom)) {
                    reader->words.push_back({text.get(), left, top, right - left, bottom - top, line,
                                             static_cast<int32_t>(at->Confidence(Word))});
                    reader->texts.push_back(std::move(text));
                }
                if (at->IsAtFinalElement(Line, Word))
                    ++line;
            } while (at->Next(Word));
        }
        tesseract.Clear();
        *words = reader->words.data();
        *count = reader->words.size();
        return 0;
    } catch (...) {
        return 2;
    }
}

void ocr_free(ocr_reader *reader)
{
    try {
        delete reader;
    } catch (...) {
    }
}
