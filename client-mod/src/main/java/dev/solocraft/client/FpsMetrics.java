package dev.solocraft.client;

import net.minecraft.client.MinecraftClient;

import java.util.Arrays;

/** Zero-allocation rolling frame & tick-spike metrics for SM Craft Client. */
public final class FpsMetrics {
    private static final long WINDOW_NANOS = 4_000_000_000L;
    private static final long HIST_STEP_NANOS = 250_000_000L;
    private static final long UPDATE_STEP_NANOS = 250_000_000L;
    private static final int CAPACITY = 1024;
    private static final int HIST_CAP = 20;
    private static final long[] TIMES = new long[CAPACITY];
    private static final long[] STAMPS = new long[CAPACITY];
    private static final long[] SORT_SCRATCH = new long[CAPACITY];
    private static final int[] HIST = new int[HIST_CAP];
    private static int head, size, averageFps, onePercentLow;
    private static int histHead, histSize, histMax = 60, windowMinFps;
    private static double averageMs, windowSeconds;
    private static long lastFrame, lastUpdate, lastHistSample;
    private static long histAccumNs;
    private static int histFrames;

    // Tick-spike detector (updated once per client tick = 20Hz)
    private static long lastTickNs, spikeMs, spikeSeenNs;

    private FpsMetrics() {}

    public static void recordTick() {
        long now = System.nanoTime();
        if (lastTickNs != 0) {
            long ms = (now - lastTickNs) / 1_000_000L;
            if (ms > 80) {
                spikeMs = ms;
                spikeSeenNs = now;
            }
        }
        lastTickNs = now;
        if (spikeMs > 0 && now - spikeSeenNs > 5_000_000_000L) {
            spikeMs = 0;
        }
    }

    public static long recentSpikeMs() {
        return spikeMs;
    }

    public static void capture(MinecraftClient mc) {
        if (mc.player == null) {
            lastFrame = 0;
            return;
        }
        long now = System.nanoTime();
        if (lastFrame != 0) {
            long elapsed = Math.max(1L, now - lastFrame);
            if (size == CAPACITY) {
                head = (head + 1) & (CAPACITY - 1);
                size--;
            }
            int tail = (head + size) & (CAPACITY - 1);
            TIMES[tail] = elapsed;
            STAMPS[tail] = now;
            size++;
            histAccumNs += elapsed;
            histFrames++;
            if (lastHistSample == 0) lastHistSample = now;
            if (now - lastHistSample >= HIST_STEP_NANOS && histFrames > 0) {
                int sampleFps = (int) Math.max(1L, Math.round(histFrames * 1_000_000_000.0 / Math.max(1L, histAccumNs)));
                if (histSize == HIST_CAP) {
                    histHead = (histHead + 1) % HIST_CAP;
                    histSize--;
                }
                HIST[(histHead + histSize) % HIST_CAP] = sampleFps;
                histSize++;
                int peak = 60, min = sampleFps;
                for (int i = 0; i < histSize; i++) {
                    int v = HIST[(histHead + i) % HIST_CAP];
                    if (v > peak) peak = v;
                    if (v < min) min = v;
                }
                histMax = peak;
                windowMinFps = min;
                histAccumNs = 0;
                histFrames = 0;
                lastHistSample = now;
            }
        }
        lastFrame = now;
        while (size > 0 && now - STAMPS[head] > WINDOW_NANOS) {
            head = (head + 1) & (CAPACITY - 1);
            size--;
        }
        if (lastUpdate == 0 || now - lastUpdate >= UPDATE_STEP_NANOS) {
            calculate(now);
        }
    }

    private static void calculate(long now) {
        lastUpdate = now;
        if (size == 0) {
            averageFps = onePercentLow = 0;
            averageMs = windowSeconds = 0;
            return;
        }
        int newest = (head + size - 1) & (CAPACITY - 1);
        windowSeconds = Math.min(4.0, Math.max(0.0, (STAMPS[newest] - STAMPS[head]) / 1_000_000_000.0));
        long total = 0;
        for (int i = 0; i < size; i++) {
            long t = TIMES[(head + i) & (CAPACITY - 1)];
            total += t;
            SORT_SCRATCH[i] = t;
        }
        averageFps = (int) Math.round(size * 1_000_000_000.0 / Math.max(1L, total));
        averageMs = total / (double) size / 1_000_000.0;
        Arrays.sort(SORT_SCRATCH, 0, size);
        int percentile = Math.min(size - 1, Math.max(0, (int) Math.ceil(size * 0.99) - 1));
        onePercentLow = (int) Math.round(1_000_000_000.0 / Math.max(1L, SORT_SCRATCH[percentile]));
    }

    public static int averageFps() { return averageFps; }
    public static int onePercentLow() { return onePercentLow; }
    public static double averageMs() { return averageMs; }
    public static double windowSeconds() { return windowSeconds; }
    public static boolean hasFullWindow() { return size >= 120 || windowSeconds >= 3.5; }
    public static int historyCount() { return histSize; }
    public static int historyCapacity() { return HIST_CAP; }
    public static int historyAt(int idx) { return HIST[(histHead + idx) % HIST_CAP]; }
    public static int historyMax() { return histMax; }
    public static int windowMinFps() { return windowMinFps; }
}
