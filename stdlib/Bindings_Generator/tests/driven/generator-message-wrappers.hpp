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
SEL s_kshared = sel_registerName("shared");
SEL s_kinit = sel_registerName("init");
SEL s_kscreen = sel_registerName("screen");
SEL s_klabel = sel_registerName("label");
SEL s_ksetLabel_index_ = sel_registerName("setLabel:index:");
SEL s_kisBusy = sel_registerName("isBusy");
}

namespace NS {
template <class Self, class Base = class Object>
struct Referencing : public Base {};

class Object : public Referencing<Object, objc_object> {
public:
    template <class Result, class... Args>
    static Result sendMessage(const void *object, SEL selector, Args... args);

    template <class Self>
    Self *init() {
        return sendMessage<Self *>(this, Private::s_kinit);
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
    Queue *init();
    bool isBusy() const;
    bool busy() const;
};

class Layer : public NS::Referencing<Layer> {
public:
    const char *label() const;
    class Screen *screen() const;
};

class Note : public NS::Referencing<Note, Resource> {};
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
inline GPU::Queue *GPU::Queue::init() {
    return NS::Object::init<GPU::Queue>();
}
inline bool GPU::Queue::isBusy() const {
    return Object::sendMessage<bool>(this, Private::s_kisBusy);
}
inline bool GPU::Queue::busy() const {
    return Object::sendMessage<bool>(this, Private::s_kisBusy);
}
inline GPU::Screen *GPU::Layer::screen() const {
    return Object::sendMessage<Screen *>(this, Private::s_kscreen);
}
inline const char *GPU::Layer::label() const {
    return Object::sendMessage<const char *>(this, Private::s_klabel);
}
