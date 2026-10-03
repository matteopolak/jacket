// A root interface from a system header, as IUnknown comes from unknwn.h for the Direct3D headers.
struct Root {
    virtual unsigned long AddRef() = 0;
    virtual unsigned long Release() = 0;
};
