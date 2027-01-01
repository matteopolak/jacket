// C++ classes that wrap Objective-C objects, in the form metal-cpp writes them.
extern "C" {
typedef struct objc_class *Class;
typedef struct objc_selector *SEL;
struct objc_object {
    Class isa;
};
Class objc_lookUpClass(const char *name);
SEL sel_registerName(const char *name);
}

namespace Private {
Class s_kNSObject = objc_lookUpClass("NSObject");
Class s_kGPUQueue = objc_lookUpClass("GPUQueue");
Class s_kGPULayer = objc_lookUpClass("GPULayer");
Class s_kGPUNote = objc_lookUpClass("GPUNote");
Class s_kGPUPage = objc_lookUpClass("GPUPage");
SEL s_kshared = sel_registerName("shared");
SEL s_kalloc = sel_registerName("alloc");
SEL s_kinit = sel_registerName("init");
SEL s_kscreen = sel_registerName("screen");
SEL s_kpage = sel_registerName("page");
SEL s_klabel = sel_registerName("label");
SEL s_ksetLabel_index_ = sel_registerName("setLabel:index:");
SEL s_kisBusy = sel_registerName("isBusy");
}

namespace NS {
// metal-cpp exports its templates, so an instance has the attribute as a child of its own.
template <class Self, class Base = class Object>
class __attribute__((visibility("default"))) Referencing : public Base {};

// A base that is another instance, of the template's own arguments.
template <class Self, class Base = class Object>
class Copying : public Referencing<Self, Base> {};

class Object : public Referencing<Object, objc_object> {
public:
    template <class Result, class... Args>
    static Result sendMessage(const void *object, SEL selector, Args... args);

    template <class Self>
    Self *init() {
        return sendMessage<Self *>(this, Private::s_kinit);
    }
    template <class Self>
    static Self *alloc(const char *name) {
        return sendMessage<Self *>(objc_lookUpClass(name), Private::s_kalloc);
    }
};
}

namespace GPU {
struct Range {
    unsigned long start, end;
};

class Resource : public NS::Referencing<Resource> {
public:
    const char *label() const;
    void setLabel(const char *label, unsigned long index);
    void setLabel(const char *label) { setLabel(label, 0); }
    bool isBusy() const;
};

class Queue : public NS::Referencing<Queue> {
public:
    static Queue *shared();
    static Queue *alloc();
    Queue *init();
    bool isBusy() const;
    bool busy() const;
    void wait(int count) const;
    ~Queue();
};

class Layer : public NS::Referencing<Layer> {
public:
    const char *label() const;
    class Screen *screen() const;
    class Page *page() const;
};

class Note : public NS::Referencing<Note, Resource> {};

class Page : public NS::Copying<Page> {};
}

inline const char *GPU::Resource::label() const {
    return Object::sendMessage<const char *>(this, Private::s_klabel);
}
inline void GPU::Resource::setLabel(const char *label, unsigned long index) {
    Object::sendMessage<void>(this, Private::s_ksetLabel_index_, label, index);
}
inline bool GPU::Resource::isBusy() const {
    return Object::sendMessage<bool>(this, Private::s_kisBusy);
}
inline GPU::Queue *GPU::Queue::shared() {
    return Object::sendMessage<GPU::Queue *>(Private::s_kGPUQueue, Private::s_kshared);
}
inline GPU::Queue *GPU::Queue::alloc() {
    return NS::Object::alloc<GPU::Queue>("GPUQueue");
}
inline GPU::Queue *GPU::Queue::init() {
    return NS::Object::init<GPU::Queue>();
}
inline bool GPU::Queue::isBusy() const {
    return Object::sendMessage<bool>(this, Private::s_kisBusy);
}
inline bool GPU::Queue::busy() const {
    return Object::sendMessage<bool>(this, Private::s_kisBusy);
}
inline void GPU::Queue::wait(int count) const {
    while (count-- > 0) isBusy();
}
inline GPU::Screen *GPU::Layer::screen() const {
    return Object::sendMessage<Screen *>(this, Private::s_kscreen);
}
inline GPU::Page *GPU::Layer::page() const {
    return Object::sendMessage<Page *>(this, Private::s_kpage);
}
inline const char *GPU::Layer::label() const {
    return Object::sendMessage<const char *>(this, Private::s_klabel);
}
