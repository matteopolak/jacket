struct Float4 {
    float x, y, z, w;
};

Float4 zero_float4();
int next_id();

struct Soa_Float3 {
    Float4 x = zero_float4();
    Float4 y = zero_float4();
    int lanes = 4;
};

struct Ticket {
    int id = 2 * next_id();
};

void reset(Soa_Float3 *value, int first = next_id(), int count = 4);
