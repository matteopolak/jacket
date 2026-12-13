struct Guid { unsigned data1; };
struct Blob { virtual unsigned size() = 0; };
extern "C" const Guid IID_Blob;

// A template with one inline specialization per interface, as COM headers use to read an interface's identifier.
template<typename T> const Guid &identifier_of();
template<> inline const Guid &identifier_of<Blob>() { return IID_Blob; }

inline unsigned helper(unsigned value) { return value + 1; }

unsigned exported(unsigned value);
