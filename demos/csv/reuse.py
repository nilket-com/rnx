import matplotlib.pyplot as plt
import numpy as np


def make(t, y):
    fig, ax = plt.subplots(figsize=(960/72, 540/72), dpi=72)
    ax.set(title="Two frequencies, one signal",
           xlabel="Time (s)", ylabel="Amplitude",
           xlim=(0, 10), ylim=(-2, 2),
           xticks=range(11), yticks=np.arange(-2, 2.1, 0.5))
    ax.grid()
    ax.plot(t, y, color="#00777b", lw=4)
    return fig


plt.rcParams["path.simplify"] = False
fig = make(*np.loadtxt("data/signal.csv", delimiter=",", unpack=True))
fig.savefig("signal.svg")
fig.savefig("signal.png")
