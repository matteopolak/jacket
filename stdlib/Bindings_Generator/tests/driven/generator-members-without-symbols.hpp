struct Copied {
    Copied();
    void open();

private:
    Copied(const Copied &);
    Copied &operator=(const Copied &);
    void hidden();
    static int secret();
    virtual void step();
};

struct Task {
    virtual void process(int count) = 0;
    virtual void done();
    virtual ~Task() = 0;
};
