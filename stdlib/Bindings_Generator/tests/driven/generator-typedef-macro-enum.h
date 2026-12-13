typedef int clk_t;

#define CLK_REAL 0
#define CLK_MONO 1
#define CLK_RAW (CLK_MONO + 3)
#define CLK_OFFSET_NS 10000000000L
#define CLKS_MASK (CLK_REAL | CLK_MONO)
#define OTHER_VALUE 9

struct clk_pair {
    clk_t first;
    clk_t second;
};

typedef enum { _CLM_REAL = 0, _CLM_MONO = 6, _CLM_RAW = 4 } clm_t;
#define CLM_REAL _CLM_REAL
#define CLM_MONO _CLM_MONO
#define CLM_RAW _CLM_RAW
