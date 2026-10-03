typedef enum {
    _CLK_A = 0,
#define CLK_A _CLK_A
    _CLK_B = 6,
#define CLK_B _CLK_B
} clk_t;
#define CLK_COUNT 2

typedef enum {
    PORT_KIND = 0,
    PORT_OTHER = 4,
} port_t;
#define PORT_KIND PORT_KIND
