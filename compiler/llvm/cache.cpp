// Native cache for the Linux LLVM compiler only. The linker never consumes a
// path inside the cache. Each build gets a private copy of each checked object.
#include <llvm-c/Core.h>
#include <llvm-c/TargetMachine.h>
#include <llvm/Bitcode/BitcodeWriter.h>
#include <llvm/IR/Module.h>
#include <llvm/IR/Verifier.h>
#include <llvm/Support/BLAKE3.h>
#include <llvm/Transforms/Utils/Cloning.h>
#include <algorithm>
#include <dlfcn.h>
#include <filesystem>
#include <fstream>
#include <optional>
#include <sys/stat.h>
#include <unistd.h>

namespace {
namespace fs = std::filesystem;
using llvm::BLAKE3;
using llvm::StringRef;
using std::string;

void field(BLAKE3 &hash, StringRef value) {
    uint64_t n = value.size();
    hash.update(StringRef(reinterpret_cast<const char *>(&n), sizeof n));
    hash.update(value);
}

string digest(BLAKE3 hash) {
    auto bytes = hash.final();
    return llvm::toHex(bytes, true);
}

string key(StringRef value) {
    BLAKE3 hash;
    field(hash, value);
    return digest(hash);
}

string read_file(const fs::path &path) {
    if (!fs::is_regular_file(path)) throw std::runtime_error("not a file");
    std::ifstream input(path, std::ios::binary | std::ios::ate);
    input.exceptions(std::ios::failbit | std::ios::badbit);
    string data(input.tellg(), '\0');
    input.seekg(0);
    input.read(data.data(), data.size());
    return data;
}

// Never overwrite through a symlink or publish a partially written artifact.
void publish(const fs::path &path, const string &data) {
    string temp = path.string() + ".XXXXXX";
    int fd = mkstemp(temp.data());
    if (fd < 0) return;
    size_t n = 0;
    while (n < data.size()) {
        auto count = write(fd, data.data() + n, data.size() - n);
        if (count <= 0) break;
        n += count;
    }
    if (close(fd) || n != data.size() || rename(temp.c_str(), path.c_str()))
        unlink(temp.c_str());
}

// Exactly the probes produced by semantic/modules.parcel. A failed observation
// is a miss, including inaccessible files that might shadow a bundled import.
string observe(const string &probe) {
    fs::path path(probe.substr(1));
    switch (probe.at(0)) {
    case 'F': return read_file(path);
    case 'C': return fs::canonical(path).string();
    case 'K': {
        auto status = fs::status(path);
        return fs::is_regular_file(status) ? "1" : fs::is_directory(status) ? "2" : "0";
    }
    case 'D': {
        std::vector<string> names;
        for (auto &entry : fs::directory_iterator(path)) {
            auto name = entry.path().filename();
            if (name.extension() == ".parcel" && name != "package.parcel")
                names.push_back(name.string());
        }
        std::sort(names.begin(), names.end());
        string result;
        for (auto &name : names) result += "/" + name;
        return result;
    }
    default: throw std::runtime_error("unknown probe");
    }
}

struct Build {
    fs::path output, root, stamp;
    bool verbose;
    BLAKE3 config, observed;
    string probes;
    size_t compiled = 0, reused = 0;

    Build(fs::path out, bool optimize, bool verbose)
        : output(out), root(out.parent_path() / ".parcel-cache"), verbose(verbose) {
        if (fs::is_symlink(root) || fs::is_symlink(output))
            throw std::runtime_error("unsafe cache path");
        fs::create_directory(root);
        stamp = root / ("llvm-" + key(output.filename().string()) + ".stamp");
        field(config, read_file("/proc/self/exe"));
        // Track the shared LLVM actually loaded, not a development symlink.
        Dl_info info{};
        struct stat lib{};
        if (!dladdr(reinterpret_cast<void *>(LLVMTargetMachineEmitToMemoryBuffer), &info)
            || !info.dli_fname || stat(info.dli_fname, &lib))
            throw std::runtime_error("unknown LLVM");
        field(config, info.dli_fname);
        field(config, std::to_string(lib.st_dev));
        field(config, std::to_string(lib.st_ino));
        field(config, std::to_string(lib.st_ctim.tv_sec));
        field(config, std::to_string(lib.st_ctim.tv_nsec));
        field(config, fs::current_path().string());
        field(config, optimize ? "O2" : "O0");
        for (auto name : {"PARCEL_CC", "PATH", "LIBRARY_PATH", "NIX_LDFLAGS",
                          "NIX_CFLAGS_COMPILE", "CPATH", "C_INCLUDE_PATH",
                          "PARCEL_STDLIB", "PARCEL_RUNTIME", "PARCEL_NET_RUNTIME"}) {
            auto value = getenv(name);
            field(config, value ? "+" + string(value) : "-");
        }
        auto runtime = getenv("PARCEL_RUNTIME"), net = getenv("PARCEL_NET_RUNTIME");
        fs::path host = runtime ? runtime : "std/runtime/host.c";
        field(config, read_file(host));
        field(config, read_file(host.parent_path() / "heap.c"));
        field(config, read_file(host.parent_path() / "start.S"));
        field(config, read_file(net ? net : "std/runtime/net.c"));
    }

    string signature(const fs::path &binary, StringRef manifest) {
        auto hash = config;
        field(hash, manifest);
        field(hash, read_file(binary));
        return digest(hash);
    }

    bool fresh() {
        if (access(output.c_str(), X_OK) || fs::is_symlink(stamp)) return false;
        string data = read_file(stamp);
        if (data.size() < 128 || data.compare(0, 64, signature(output, StringRef(data).drop_front(64))))
            return false;
        BLAKE3 replay;
        for (size_t i = 128; i < data.size();) {
            auto end = data.find('\0', i);
            if (end == string::npos) return false;
            field(replay, observe(data.substr(i, end - i)));
            i = end + 1;
        }
        return !data.compare(64, 64, digest(replay));
    }

    void emit(LLVMTargetMachineRef machine, llvm::Module &module, const string &path, size_t count) {
        // Bitcode includes referenced signatures, constants, target layout and
        // current DWARF locations. Never reuse a body with stale debug metadata.
        llvm::SmallVector<char, 0> bits;
        llvm::raw_svector_ostream stream(bits);
        llvm::WriteBitcodeToFile(module, stream);
        auto hash = config;
        field(hash, stream.str());
        auto id = digest(hash);
        auto file = root / ("llvm-" + id + ".obj");
        string object;
        try {
            if (!fs::is_symlink(file)) {
                auto data = read_file(file);
                if (data.size() > 64 && !data.compare(0, 64, key(id + data.substr(64))))
                    object = data.substr(64);
            }
        } catch (const std::exception &) {}
        if (object.empty()) {
            LLVMMemoryBufferRef buffer = nullptr;
            char *error = nullptr;
            if (LLVMTargetMachineEmitToMemoryBuffer(machine, llvm::wrap(&module),
                                                    LLVMObjectFile, &error, &buffer)) {
                if (error) { fprintf(stderr, "%s\n", error); LLVMDisposeMessage(error); }
                throw std::runtime_error("object generation failed");
            }
            object.assign(LLVMGetBufferStart(buffer), LLVMGetBufferSize(buffer));
            LLVMDisposeMemoryBuffer(buffer);
            publish(file, key(id + object) + object);
            compiled += count;
        } else {
            reused += count;
        }
        std::ofstream out(path, std::ios::binary);
        out.exceptions(std::ios::failbit | std::ios::badbit);
        out.write(object.data(), object.size());
        out.close();
    }
};

std::optional<Build> build;
int64_t objects = 1;
} // namespace

extern "C" int64_t llvm_cache_start(const char *output, int32_t optimize, int32_t verbose) {
    objects = 1;
    try { build.emplace(output, optimize, verbose); }
    catch (const std::exception &) { return 0; }
    return 1;
}

extern "C" void llvm_cache_input(const char *value) {
    if (build) field(build->config, value);
}

extern "C" void llvm_cache_watch(const char *probe, const char *value, size_t n) {
    if (!build) return;
    build->probes += probe;
    build->probes += '\0';
    field(build->observed, StringRef(value, n));
}

extern "C" int64_t llvm_cache_fresh() {
    try {
        if (!build || !build->fresh()) return 0;
        if (build->verbose) fprintf(stderr, "fresh %s\n", build->output.c_str());
        build.reset();
        return 1;
    } catch (const std::exception &) { return 0; }
}

extern "C" void llvm_cache_save(const char *binary) {
    if (!build) return;
    try {
        auto manifest = digest(build->observed) + build->probes;
        publish(build->stamp, build->signature(binary, manifest) + manifest);
    } catch (const std::exception &) {}
    if (build->verbose)
        fprintf(stderr, "compiled %zu, reused %zu\n", build->compiled, build->reused);
    build.reset();
}

extern "C" int64_t llvm_cache_objects() { return objects; }

// Return 1 for the ordinary uncached path, 0 on success, -1 on emission errors.
extern "C" int64_t llvm_cache_emit(LLVMTargetMachineRef machine, LLVMModuleRef raw,
                                   const char *path, int32_t optimized) {
    if (!build) return 1;
    try {
        auto &module = *llvm::unwrap(raw);
        std::vector<const llvm::Function *> functions;
        for (auto &f : module)
            if (!f.isDeclaration()) functions.push_back(&f);

        // Preserve whole-program O2. At O0, use one object per function for
        // small programs, bounding the module cloning and linker fan-out at 16.
        if (optimized || functions.size() < 2) {
            build->emit(machine, module, path, functions.size());
            return 0;
        }
        size_t width = (functions.size() + 15) / 16;
        for (size_t i = 0; i < functions.size(); i += width) {
            auto first = functions.begin() + i;
            auto last = first + std::min(width, functions.size() - i);
            llvm::ValueToValueMapTy values;
            auto part = llvm::CloneModule(module, values, [&](const llvm::GlobalValue *v) {
                return !llvm::isa<llvm::Function>(v) || std::find(first, last, v) != last;
            });
            // Private data and the local write helper are module-local.
            // Trim unrelated declarations/constants before fingerprinting.
            for (auto &f : llvm::make_early_inc_range(*part))
                if (f.isDeclaration() && f.use_empty()) f.eraseFromParent();
            for (auto &g : llvm::make_early_inc_range(part->globals()))
                if (g.use_empty()) g.eraseFromParent();
            if (!part->getFunction("parcel_write_all")) LLVMSetModuleInlineAsm2(llvm::wrap(part.get()), "", 0);
            if (llvm::verifyModule(*part, &llvm::errs())) return -1;
            string name = path;
            if (i) name += "." + std::to_string(objects++);
            build->emit(machine, *part, name, last - first);
        }
        return 0;
    } catch (const std::exception &error) {
        fprintf(stderr, "LLVM incremental emission: %s\n", error.what());
        return -1;
    }
}
