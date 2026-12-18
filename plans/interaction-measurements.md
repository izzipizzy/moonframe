# Interaction measurements

Milliseconds, excluding sample zero from each series. Nearest-rank p95 is the maximum for 10 observations. Extra decimal places retain arithmetic precision only.

## First campaign, Finder reference

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| finder | 20 | 79.8050 | 125.670 | 55.770 | 211.960 |
| gpui | 20 | 79.1550 | 119.410 | 55.490 | 125.090 |
| rune | 20 | 116.4000 | 138.570 | 114.360 | 182.620 |

## Second campaign, tracing disabled

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| rune-before A | 10 | 124.1350 | 125.450 | 108.790 | 125.450 |
| rune-before B | 10 | 123.4500 | 139.880 | 120.010 | 139.880 |
| rune-before | 20 | 123.8000 | 125.450 | 108.790 | 139.880 |
| rune-both A | 10 | 106.1550 | 131.780 | 95.900 | 131.780 |
| rune-both B | 10 | 104.8500 | 123.410 | 88.340 | 123.410 |
| rune-both | 20 | 106.1550 | 127.800 | 88.340 | 131.780 |
| gpui A | 10 | 72.3950 | 119.300 | 51.930 | 119.300 |
| gpui B | 10 | 104.5400 | 118.100 | 45.820 | 118.100 |
| gpui | 20 | 92.2400 | 118.100 | 45.820 | 119.300 |

## Tracing enabled, intervals within each click

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| rune-before press → send | 10 | 16.8375 | 18.269 | 15.593 | 18.269 |
| rune-before send → updated | 10 | 0.0880 | 0.104 | 0.077 | 0.104 |
| rune-before updated → settled | 10 | 0.1775 | 0.295 | 0.170 | 0.295 |
| rune-before settled → enqueue | 10 | 15.9165 | 18.832 | 13.815 | 18.832 |
| rune-before enqueue → receive | 10 | 0.0560 | 0.071 | 0.043 | 0.071 |
| rune-before receive → index | 10 | 0.0400 | 0.057 | 0.036 | 0.057 |
| rune-before index → indexed | 10 | 5.1240 | 5.787 | 4.757 | 5.787 |
| rune-before indexed → publish | 10 | 0.0435 | 0.057 | 0.033 | 0.057 |
| rune-before publish → apply | 10 | 11.3660 | 13.072 | 10.087 | 13.072 |
| rune-before apply → applied | 10 | 21.3645 | 22.760 | 20.843 | 22.760 |
| rune-before applied → build | 10 | 0.0675 | 0.086 | 0.046 | 0.086 |
| rune-before build → built | 10 | 3.3395 | 3.776 | 3.092 | 3.776 |
| rune-before built → visible_us | 10 | 49.0955 | 50.156 | 47.615 | 50.156 |
| rune-before total | 10 | 124.1700 | 125.430 | 122.880 | 125.430 |
| rune-viewport press → send | 10 | 1.9135 | 6.347 | 1.395 | 6.347 |
| rune-viewport send → updated | 10 | 0.1025 | 0.262 | 0.077 | 0.262 |
| rune-viewport updated → settled | 10 | 0.2890 | 0.645 | 0.191 | 0.645 |
| rune-viewport settled → enqueue | 10 | 20.4670 | 25.449 | 13.621 | 25.449 |
| rune-viewport enqueue → receive | 10 | 0.0775 | 0.350 | 0.045 | 0.350 |
| rune-viewport receive → index | 10 | 0.0745 | 0.716 | 0.036 | 0.716 |
| rune-viewport index → indexed | 10 | 8.2840 | 20.876 | 5.171 | 20.876 |
| rune-viewport indexed → publish | 10 | 0.0640 | 0.772 | 0.029 | 0.772 |
| rune-viewport publish → apply | 10 | 10.9990 | 14.966 | 5.936 | 14.966 |
| rune-viewport apply → applied | 10 | 2.4940 | 3.780 | 1.685 | 3.780 |
| rune-viewport applied → build | 10 | 0.0380 | 0.053 | 0.022 | 0.053 |
| rune-viewport build → built | 10 | 0.3530 | 0.522 | 0.253 | 0.522 |
| rune-viewport built → visible_us | 10 | 72.0845 | 89.681 | 70.022 | 89.681 |
| rune-viewport total | 10 | 118.5200 | 150.970 | 109.640 | 150.970 |
| rune-both press → send | 10 | 1.4955 | 6.065 | 1.286 | 6.065 |
| rune-both send → updated | 10 | 0.0835 | 0.167 | 0.071 | 0.167 |
| rune-both updated → settled | 10 | 0.2275 | 0.816 | 0.173 | 0.816 |
| rune-both settled → enqueue | 10 | 0.0095 | 0.038 | 0.007 | 0.038 |
| rune-both enqueue → receive | 10 | 0.0300 | 0.062 | 0.019 | 0.062 |
| rune-both receive → index | 10 | 0.0510 | 0.144 | 0.030 | 0.144 |
| rune-both index → indexed | 10 | 5.7180 | 20.084 | 5.036 | 20.084 |
| rune-both indexed → publish | 10 | 0.0735 | 0.126 | 0.046 | 0.126 |
| rune-both publish → apply | 10 | 14.2775 | 21.010 | 4.272 | 21.010 |
| rune-both apply → applied | 10 | 1.9405 | 5.600 | 1.709 | 5.600 |
| rune-both applied → build | 10 | 0.0405 | 0.091 | 0.026 | 0.091 |
| rune-both build → built | 10 | 0.2795 | 0.726 | 0.254 | 0.726 |
| rune-both built → visible_us | 10 | 70.7895 | 84.842 | 65.847 | 84.842 |
| rune-both total | 10 | 104.9800 | 115.660 | 87.970 | 115.660 |
| gpui press → send | 10 | 1.2985 | 3.235 | 1.137 | 3.235 |
| gpui send → updated | 10 | 0.0870 | 0.130 | 0.075 | 0.130 |
| gpui updated → settled | 10 | 0.2480 | 0.589 | 0.217 | 0.589 |
| gpui settled → enqueue | 10 | 0.0185 | 0.049 | 0.011 | 0.049 |
| gpui enqueue → receive | 10 | 0.0260 | 0.069 | 0.020 | 0.069 |
| gpui receive → index | 10 | 0.0405 | 0.087 | 0.031 | 0.087 |
| gpui index → indexed | 10 | 5.1845 | 9.991 | 4.801 | 9.991 |
| gpui indexed → publish | 10 | 0.0550 | 0.087 | 0.035 | 0.087 |
| gpui publish → apply | 10 | 0.0390 | 0.058 | 0.028 | 0.058 |
| gpui apply → applied | 10 | 1.8695 | 2.221 | 1.691 | 2.221 |
| gpui applied → build | 10 | 5.4150 | 12.360 | 0.072 | 12.360 |
| gpui build → built | 10 | 0.4130 | 0.489 | 0.354 | 0.489 |
| gpui built → visible_us | 10 | 82.3710 | 98.011 | 32.705 | 98.011 |
| gpui total | 10 | 92.3100 | 107.070 | 53.490 | 107.070 |
| rune-submitted press → send | 10 | 2.2310 | 5.252 | 1.486 | 5.252 |
| rune-submitted send → updated | 10 | 0.1145 | 0.353 | 0.094 | 0.353 |
| rune-submitted updated → settled | 10 | 0.2700 | 0.793 | 0.185 | 0.793 |
| rune-submitted settled → enqueue | 10 | 0.0140 | 0.059 | 0.008 | 0.059 |
| rune-submitted enqueue → receive | 10 | 0.0400 | 0.156 | 0.025 | 0.156 |
| rune-submitted receive → index | 10 | 0.0645 | 0.290 | 0.038 | 0.290 |
| rune-submitted index → indexed | 10 | 6.6055 | 18.098 | 5.243 | 18.098 |
| rune-submitted indexed → publish | 10 | 0.0985 | 0.139 | 0.073 | 0.139 |
| rune-submitted publish → apply | 10 | 10.2230 | 17.492 | 0.343 | 17.492 |
| rune-submitted apply → applied | 10 | 2.2010 | 7.686 | 1.799 | 7.686 |
| rune-submitted applied → build | 10 | 0.0655 | 0.152 | 0.036 | 0.152 |
| rune-submitted build → built | 10 | 0.2995 | 0.789 | 0.265 | 0.789 |
| rune-submitted built → submitted | 10 | 0.7190 | 1.814 | 0.664 | 1.814 |
| rune-submitted submitted → visible_us | 10 | 71.1720 | 109.614 | 65.511 | 109.614 |
| rune-submitted total | 10 | 97.6800 | 140.490 | 88.390 | 140.490 |
| gpui-submitted press → send | 10 | 2.4055 | 4.632 | 1.211 | 4.632 |
| gpui-submitted send → updated | 10 | 0.1355 | 0.152 | 0.088 | 0.152 |
| gpui-submitted updated → settled | 10 | 0.4105 | 0.800 | 0.220 | 0.800 |
| gpui-submitted settled → enqueue | 10 | 0.0320 | 0.096 | 0.012 | 0.096 |
| gpui-submitted enqueue → receive | 10 | 0.0500 | 2.790 | 0.021 | 2.790 |
| gpui-submitted receive → index | 10 | 0.0540 | 0.090 | 0.035 | 0.090 |
| gpui-submitted index → indexed | 10 | 11.3745 | 20.875 | 4.851 | 20.875 |
| gpui-submitted indexed → publish | 10 | 0.1040 | 0.156 | 0.034 | 0.156 |
| gpui-submitted publish → apply | 10 | 0.0885 | 0.189 | 0.034 | 0.189 |
| gpui-submitted apply → applied | 10 | 4.5570 | 9.273 | 1.674 | 9.273 |
| gpui-submitted applied → build | 10 | 1.9465 | 8.324 | 0.226 | 8.324 |
| gpui-submitted build → built | 10 | 0.7580 | 1.060 | 0.410 | 1.060 |
| gpui-submitted built → submitted | 10 | 4.2615 | 6.397 | 1.796 | 6.397 |
| gpui-submitted submitted → visible_us | 10 | 62.9445 | 97.639 | 25.736 | 97.639 |
| gpui-submitted total | 10 | 88.9550 | 120.290 | 55.380 | 120.290 |

## Conversation list in the release workspace

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| column 200 publish (200 rows) | 30 | 9.2440 | 10.086 | 8.915 | 10.107 |
| list 200 publish (64 rows) | 30 | 2.7790 | 2.898 | 2.733 | 2.907 |
| list 200 tail (64 rows) | 30 | 2.7235 | 2.806 | 2.689 | 2.953 |
| list 10000 publish (64 rows) | 30 | 2.7780 | 2.965 | 2.742 | 3.021 |
| list 10000 tail (64 rows) | 30 | 2.7300 | 2.938 | 2.701 | 3.017 |
| list 100000 publish (64 rows) | 30 | 2.8215 | 3.282 | 2.756 | 3.298 |
| list 100000 tail (64 rows) | 30 | 2.7690 | 2.977 | 2.711 | 3.032 |

## Filter race, identical recorded actions

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| full A replay | 30 | 198.3070 | 209.378 | 193.516 | 212.410 |
| full B replay | 30 | 201.4025 | 210.238 | 194.532 | 215.119 |
| full replay | 60 | 199.1865 | 209.378 | 193.516 | 215.119 |
| full last_edit_to_apply | 60 | 0.8550 | 1.021 | 0.631 | 1.097 |
| isolated A replay | 30 | 3.7445 | 4.190 | 3.192 | 4.256 |
| isolated B replay | 30 | 3.3900 | 3.641 | 3.281 | 3.696 |
| isolated replay | 60 | 3.5215 | 4.046 | 3.192 | 4.256 |
| isolated last_edit_to_apply | 60 | 0.1495 | 0.189 | 0.141 | 0.205 |

## Inbox control, prior runtime

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| column 200 publish (200 rows) | 60 | 9.5795 | 10.057 | 8.718 | 10.219 |
| list 200 publish (64 rows) | 60 | 2.8490 | 3.039 | 2.695 | 3.073 |
| list 200 tail (64 rows) | 60 | 2.8030 | 2.996 | 2.649 | 3.038 |
| list 10000 publish (64 rows) | 60 | 2.7970 | 2.954 | 2.726 | 3.081 |
| list 10000 tail (64 rows) | 60 | 2.7480 | 2.877 | 2.676 | 2.910 |
| list 100000 publish (64 rows) | 60 | 2.7715 | 2.830 | 2.705 | 2.886 |
| list 100000 tail (64 rows) | 60 | 2.7345 | 2.822 | 2.666 | 3.037 |

## Inbox control, current runtime

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| column 200 publish (200 rows) | 60 | 9.3850 | 10.180 | 8.661 | 10.459 |
| list 200 publish (64 rows) | 60 | 2.8735 | 3.136 | 2.712 | 3.258 |
| list 200 tail (64 rows) | 60 | 2.8135 | 3.042 | 2.668 | 3.254 |
| list 10000 publish (64 rows) | 60 | 2.8660 | 2.975 | 2.724 | 3.278 |
| list 10000 tail (64 rows) | 60 | 2.8060 | 2.985 | 2.680 | 3.078 |
| list 100000 publish (64 rows) | 60 | 2.7495 | 2.898 | 2.690 | 3.380 |
| list 100000 tail (64 rows) | 60 | 2.7000 | 2.884 | 2.654 | 3.282 |

## Two inboxes, offline release replay

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| full batch 0 replay | 30 | 172.9030 | 186.215 | 167.076 | 187.016 |
| full batch 3 replay | 30 | 173.1245 | 197.449 | 167.871 | 199.167 |
| full replay | 60 | 172.9030 | 187.326 | 167.076 | 199.167 |
| full apply_pair | 60 | 6.1420 | 6.615 | 5.785 | 6.682 |
| isolated batch 1 replay | 30 | 40.4850 | 41.876 | 38.234 | 41.997 |
| isolated batch 2 replay | 30 | 40.5190 | 42.665 | 39.201 | 43.146 |
| isolated replay | 60 | 40.5045 | 41.997 | 38.234 | 43.146 |
| isolated apply_pair | 60 | 6.2310 | 6.552 | 5.783 | 6.693 |

## View attribution and shared anchors, offline release replay

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| full before-a apply pair | 60 | 6.4730 | 6.961 | 6.074 | 8.019 |
| full before-b apply pair | 60 | 6.4425 | 6.711 | 6.097 | 6.895 |
| full before apply_pair | 120 | 6.4495 | 6.893 | 6.074 | 8.019 |
| full before replay | 120 | 179.1065 | 193.741 | 167.241 | 217.896 |
| full after-a apply pair | 60 | 6.4335 | 6.727 | 6.120 | 7.085 |
| full after-b apply pair | 60 | 6.4330 | 6.858 | 6.172 | 7.748 |
| full after apply_pair | 120 | 6.4335 | 6.858 | 6.120 | 7.748 |
| full after replay | 120 | 179.2285 | 188.879 | 170.233 | 217.850 |
| isolated before-a apply pair | 60 | 6.8295 | 14.013 | 6.220 | 26.025 |
| isolated before-b apply pair | 60 | 6.2495 | 6.563 | 5.966 | 6.810 |
| isolated before apply_pair | 120 | 6.4815 | 10.452 | 5.966 | 26.025 |
| isolated before replay | 120 | 42.0735 | 65.472 | 39.428 | 100.106 |
| isolated after-a apply pair | 60 | 6.4335 | 6.865 | 5.977 | 7.026 |
| isolated after-b apply pair | 60 | 6.4655 | 6.884 | 6.091 | 7.243 |
| isolated after apply_pair | 120 | 6.4525 | 6.884 | 5.977 | 7.243 |
| isolated after replay | 120 | 42.1095 | 45.047 | 39.157 | 48.759 |

## Two visible windows, tracing disabled

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| gpui before | 10 | 82.4600 | 116.025 | 51.228 | 116.025 |
| gpui after | 10 | 63.8960 | 117.646 | 54.068 | 117.646 |
| rune before | 10 | 48.6160 | 66.786 | 36.581 | 66.786 |
| rune after | 10 | 42.2710 | 66.844 | 36.540 | 66.844 |

## Two visible windows, traced across a restart

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| gpui post to enqueue | 6 | 4.0520 | 9.725 | 1.536 | 9.725 |
| gpui enqueue to publish | 6 | 14.4140 | 21.307 | 5.290 | 21.307 |
| gpui publish to accept | 6 | 0.0510 | 1.103 | 0.023 | 1.103 |
| gpui accept to build | 6 | 14.5170 | 16.150 | 3.883 | 16.150 |
| gpui build to draw callback | 6 | 2.1645 | 4.546 | 2.098 | 4.546 |
| gpui draw callback to visible | 6 | 30.5585 | 44.410 | 30.365 | 44.410 |
| gpui post to visible | 6 | 61.2970 | 89.536 | 55.053 | 89.536 |
| rune post to enqueue | 6 | 3.1780 | 41.433 | 1.691 | 41.433 |
| rune enqueue to publish | 6 | 8.9690 | 13.609 | 5.498 | 13.609 |
| rune publish to accept | 6 | 13.5925 | 17.121 | 2.218 | 17.121 |
| rune accept to build | 6 | 4.1385 | 6.015 | 2.146 | 6.015 |
| rune build to draw callback | 6 | 0.6805 | 1.261 | 0.525 | 1.261 |
| rune draw callback to visible | 6 | 20.1360 | 33.313 | 18.816 | 33.313 |
| rune post to visible | 6 | 55.6315 | 81.482 | 43.645 | 81.482 |

## Shared workspace, two inboxes in release mode

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| first full view | 60 | 6.4722 | 16.403 | 6.057 | 28.002 |
| first full rows | 60 | 0.1787 | 0.215 | 0.153 | 0.528 |
| first full other | 60 | 0.1251 | 0.286 | 0.077 | 0.531 |
| first full apply pair | 60 | 6.7635 | 16.885 | 6.287 | 28.497 |
| first isolated view | 60 | 6.3168 | 6.721 | 6.015 | 8.022 |
| first isolated rows | 60 | 0.1700 | 0.189 | 0.151 | 0.203 |
| first isolated other | 60 | 0.0665 | 0.096 | 0.039 | 0.113 |
| first isolated apply pair | 60 | 6.5585 | 7.010 | 6.216 | 8.299 |
| repeat full view | 60 | 6.3321 | 6.635 | 5.914 | 7.396 |
| repeat full rows | 60 | 0.1727 | 0.196 | 0.154 | 0.213 |
| repeat full other | 60 | 0.1017 | 0.143 | 0.057 | 0.160 |
| repeat full apply pair | 60 | 6.6007 | 6.955 | 6.127 | 7.737 |
| repeat isolated view | 60 | 6.3478 | 6.679 | 6.086 | 6.773 |
| repeat isolated rows | 60 | 0.1745 | 0.190 | 0.154 | 0.232 |
| repeat isolated other | 60 | 0.0698 | 0.101 | 0.046 | 0.108 |
| repeat isolated apply pair | 60 | 6.6015 | 6.975 | 6.297 | 7.062 |

## Two inboxes on the Mac, headless winner steps

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| gpui Base right | 10 | 4.9270 | 5.536 | 4.553 | 5.536 |
| gpui Base left | 10 | 4.8650 | 5.596 | 4.552 | 5.596 |
| gpui Current right | 10 | 4.8050 | 5.469 | 4.562 | 5.469 |
| gpui Current left | 10 | 4.8475 | 5.161 | 4.707 | 5.161 |
| rune Base right | 10 | 3.6945 | 4.479 | 3.423 | 4.479 |
| rune Base left | 10 | 3.5460 | 4.008 | 3.293 | 4.008 |
| rune Current right | 10 | 3.8195 | 4.159 | 3.592 | 4.159 |
| rune Current left | 10 | 3.6635 | 4.129 | 3.423 | 4.129 |

## Native trace controls in the VM, post to visible with tracing disabled

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| gpui before | 10 | 110.3780 | 151.804 | 58.593 | 151.804 |
| gpui after | 10 | 78.0690 | 114.391 | 59.227 | 114.391 |
| rune before | 10 | 47.5265 | 64.580 | 40.607 | 64.580 |
| rune after | 10 | 58.1510 | 69.899 | 36.555 | 69.899 |

## Native host intervals in the VM, tracing enabled

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| gpui accept to apply | 6 | 1.9075 | 2.506 | 1.784 | 2.506 |
| gpui apply to delivery | 6 | 0.0155 | 0.026 | 0.013 | 0.026 |
| gpui delivery to build | 6 | 2.9680 | 12.216 | 0.103 | 12.216 |
| gpui build to built | 6 | 0.4610 | 0.598 | 0.395 | 0.598 |
| gpui accepted to built | 6 | 5.8765 | 14.601 | 2.421 | 14.601 |
| gpui draw callback to visible | 6 | 63.3915 | 96.737 | 30.051 | 96.737 |
| gpui post to visible | 6 | 81.3045 | 115.476 | 45.041 | 115.476 |
| rune publish to wake | 6 | 0.0060 | 0.006 | 0.006 | 0.006 |
| rune wake to poll | 6 | 16.9395 | 19.720 | 6.140 | 19.720 |
| rune poll to drain | 6 | 0.0625 | 0.069 | 0.045 | 0.069 |
| rune drain to accept | 6 | 0.0100 | 0.019 | 0.008 | 0.019 |
| rune published to accepted | 6 | 17.0200 | 19.779 | 6.220 | 19.779 |
| rune draw callback to visible | 6 | 21.0390 | 34.192 | 19.317 | 34.192 |
| rune post to visible | 6 | 47.4450 | 63.624 | 37.819 | 63.624 |

## Rune frame starts, separate VM run with optional upstream patch

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| wake to last event | 10 | 0.0565 | 0.171 | 0.038 | 0.171 |
| last event to draw | 10 | 14.7475 | 19.345 | 8.702 | 19.345 |
| draw to acquire | 10 | 0.0150 | 0.021 | 0.011 | 0.021 |
| acquire | 10 | 0.0605 | 0.070 | 0.050 | 0.070 |
| acquired to poll | 10 | 0.0060 | 0.007 | 0.004 | 0.007 |
| wake to poll | 10 | 14.8755 | 19.471 | 8.840 | 19.471 |

## Release controls, paired inbox updates (ms unless marked %)

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| full before pair | 60 | 6.4777 | 6.955 | 5.939 | 7.137 |
| full before view | 60 | 6.2324 | 6.683 | 5.723 | 6.816 |
| full before view % of pair | 60 | 96.1837 | 96.582 | 94.974 | 96.657 |
| full before rows | 60 | 0.1663 | 0.182 | 0.144 | 0.203 |
| full before rows % of pair | 60 | 2.5461 | 2.762 | 2.372 | 2.977 |
| full after pair | 60 | 4.1896 | 4.586 | 3.913 | 4.688 |
| full after view | 60 | 4.0068 | 4.346 | 3.771 | 4.448 |
| full after view % of pair | 60 | 95.8223 | 96.338 | 94.208 | 96.470 |
| full after rows | 60 | 0.1074 | 0.120 | 0.097 | 0.132 |
| full after rows % of pair | 60 | 2.5557 | 2.749 | 2.409 | 2.876 |
| isolated before pair | 60 | 6.4841 | 6.930 | 6.117 | 7.212 |
| isolated before view | 60 | 6.2675 | 6.692 | 5.934 | 6.949 |
| isolated before view % of pair | 60 | 96.6841 | 96.972 | 95.428 | 97.190 |
| isolated before rows | 60 | 0.1694 | 0.189 | 0.146 | 0.243 |
| isolated before rows % of pair | 60 | 2.5828 | 2.770 | 2.372 | 3.527 |
| isolated after pair | 60 | 4.2410 | 4.674 | 3.954 | 4.846 |
| isolated after view | 60 | 4.0900 | 4.484 | 3.830 | 4.660 |
| isolated after view % of pair | 60 | 96.4565 | 96.861 | 95.095 | 97.048 |
| isolated after rows | 60 | 0.1087 | 0.124 | 0.096 | 0.161 |
| isolated after rows % of pair | 60 | 2.5707 | 2.801 | 2.390 | 3.417 |
| full paired savings | 60 | 2.2804 | 2.746 | 1.724 | 2.824 |
| isolated paired savings | 60 | 2.2380 | 2.578 | 1.725 | 2.866 |

## Row probes, paired inbox updates (ms unless marked %)

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| full beforeProbe pair | 60 | 6.3687 | 6.964 | 5.928 | 9.401 |
| full beforeProbe view | 60 | 6.1338 | 6.667 | 5.732 | 8.967 |
| full beforeProbe view % of pair | 60 | 96.3777 | 96.620 | 93.624 | 96.772 |
| full beforeProbe root | 60 | 0.0214 | 0.038 | 0.012 | 0.105 |
| full beforeProbe root % of pair | 60 | 0.3343 | 0.565 | 0.187 | 1.120 |
| full beforeProbe calls | 60 | 1.8706 | 2.029 | 1.751 | 2.879 |
| full beforeProbe calls % of pair | 60 | 29.4065 | 29.665 | 27.923 | 30.626 |
| full beforeProbe children | 60 | 4.1295 | 4.416 | 3.877 | 5.689 |
| full beforeProbe children % of pair | 60 | 64.7548 | 65.641 | 60.519 | 65.891 |
| full fieldsProbe pair | 60 | 5.0736 | 5.373 | 4.755 | 5.554 |
| full fieldsProbe view | 60 | 4.8708 | 5.156 | 4.575 | 5.290 |
| full fieldsProbe view % of pair | 60 | 96.0545 | 96.398 | 94.932 | 96.647 |
| full fieldsProbe root | 60 | 0.0207 | 0.027 | 0.009 | 0.039 |
| full fieldsProbe root % of pair | 60 | 0.3974 | 0.520 | 0.190 | 0.776 |
| full fieldsProbe calls | 60 | 1.8474 | 1.943 | 1.748 | 2.005 |
| full fieldsProbe calls % of pair | 60 | 36.5017 | 37.136 | 35.047 | 37.498 |
| full fieldsProbe children | 60 | 2.8850 | 3.024 | 2.734 | 3.093 |
| full fieldsProbe children % of pair | 60 | 56.8157 | 57.857 | 54.748 | 58.336 |
| full treeProbe pair | 60 | 4.7289 | 5.123 | 4.371 | 5.236 |
| full treeProbe view | 60 | 4.5393 | 4.868 | 4.197 | 5.029 |
| full treeProbe view % of pair | 60 | 96.0308 | 96.405 | 94.889 | 96.502 |
| full treeProbe root | 60 | 0.0180 | 0.032 | 0.010 | 0.040 |
| full treeProbe root % of pair | 60 | 0.3852 | 0.630 | 0.217 | 0.767 |
| full treeProbe calls | 60 | 1.8484 | 1.981 | 1.736 | 2.069 |
| full treeProbe calls % of pair | 60 | 39.3294 | 39.744 | 37.757 | 39.986 |
| full treeProbe children | 60 | 2.5557 | 2.709 | 2.367 | 2.802 |
| full treeProbe children % of pair | 60 | 54.1414 | 54.937 | 52.420 | 55.331 |
| full afterProbe pair | 60 | 4.1493 | 4.486 | 3.848 | 4.536 |
| full afterProbe view | 60 | 3.9793 | 4.275 | 3.690 | 4.312 |
| full afterProbe view % of pair | 60 | 95.8407 | 96.095 | 94.396 | 96.166 |
| full afterProbe root | 60 | 0.0164 | 0.027 | 0.009 | 0.030 |
| full afterProbe root % of pair | 60 | 0.3943 | 0.612 | 0.234 | 0.657 |
| full afterProbe calls | 60 | 1.3224 | 1.406 | 1.209 | 1.467 |
| full afterProbe calls % of pair | 60 | 31.8947 | 32.384 | 31.034 | 32.778 |
| full afterProbe children | 60 | 2.5368 | 2.664 | 2.377 | 2.697 |
| full afterProbe children % of pair | 60 | 61.0239 | 62.046 | 58.404 | 62.345 |
| isolated beforeProbe pair | 60 | 6.4045 | 7.026 | 6.025 | 7.150 |
| isolated beforeProbe view | 60 | 6.2012 | 6.739 | 5.850 | 6.868 |
| isolated beforeProbe view % of pair | 60 | 96.7391 | 97.025 | 95.217 | 97.095 |
| isolated beforeProbe root | 60 | 0.0215 | 0.039 | 0.013 | 0.043 |
| isolated beforeProbe root % of pair | 60 | 0.3354 | 0.555 | 0.209 | 0.642 |
| isolated beforeProbe calls | 60 | 1.8909 | 2.040 | 1.759 | 2.075 |
| isolated beforeProbe calls % of pair | 60 | 29.1651 | 29.658 | 28.274 | 29.712 |
| isolated beforeProbe children | 60 | 4.1901 | 4.475 | 3.969 | 4.566 |
| isolated beforeProbe children % of pair | 60 | 65.2878 | 66.185 | 63.560 | 66.368 |
| isolated fieldsProbe pair | 60 | 5.1122 | 5.581 | 4.751 | 5.709 |
| isolated fieldsProbe view | 60 | 4.9341 | 5.344 | 4.588 | 5.418 |
| isolated fieldsProbe view % of pair | 60 | 96.5335 | 96.823 | 94.898 | 97.039 |
| isolated fieldsProbe root | 60 | 0.0206 | 0.033 | 0.012 | 0.035 |
| isolated fieldsProbe root % of pair | 60 | 0.4058 | 0.587 | 0.247 | 0.619 |
| isolated fieldsProbe calls | 60 | 1.8520 | 1.978 | 1.726 | 2.042 |
| isolated fieldsProbe calls % of pair | 60 | 36.0543 | 36.576 | 34.753 | 36.706 |
| isolated fieldsProbe children | 60 | 2.9548 | 3.141 | 2.760 | 3.181 |
| isolated fieldsProbe children % of pair | 60 | 57.8857 | 58.616 | 55.710 | 58.852 |
| isolated treeProbe pair | 60 | 4.7948 | 5.200 | 4.424 | 5.305 |
| isolated treeProbe view | 60 | 4.6288 | 4.959 | 4.285 | 5.081 |
| isolated treeProbe view % of pair | 60 | 96.5384 | 96.855 | 95.363 | 96.934 |
| isolated treeProbe root | 60 | 0.0216 | 0.034 | 0.012 | 0.047 |
| isolated treeProbe root % of pair | 60 | 0.4487 | 0.663 | 0.260 | 0.956 |
| isolated treeProbe calls | 60 | 1.8585 | 1.985 | 1.739 | 2.035 |
| isolated treeProbe calls % of pair | 60 | 38.8094 | 39.440 | 37.410 | 39.652 |
| isolated treeProbe children | 60 | 2.6408 | 2.783 | 2.443 | 2.874 |
| isolated treeProbe children % of pair | 60 | 54.8668 | 55.714 | 53.438 | 55.919 |
| isolated afterProbe pair | 60 | 4.2278 | 4.629 | 3.957 | 4.930 |
| isolated afterProbe view | 60 | 4.0818 | 4.433 | 3.815 | 4.724 |
| isolated afterProbe view % of pair | 60 | 96.5347 | 96.791 | 95.679 | 96.991 |
| isolated afterProbe root | 60 | 0.0180 | 0.030 | 0.008 | 0.038 |
| isolated afterProbe root % of pair | 60 | 0.4282 | 0.623 | 0.192 | 0.781 |
| isolated afterProbe calls | 60 | 1.3405 | 1.458 | 1.248 | 1.555 |
| isolated afterProbe calls % of pair | 60 | 31.5377 | 32.111 | 30.567 | 32.467 |
| isolated afterProbe children | 60 | 2.6373 | 2.802 | 2.442 | 2.963 |
| isolated afterProbe children % of pair | 60 | 61.9108 | 62.866 | 59.672 | 63.509 |
| full paired savings | 60 | 2.2869 | 2.863 | 1.704 | 5.094 |
| isolated paired savings | 60 | 2.2067 | 2.629 | 1.657 | 2.687 |

## Explorer, alternating visible selections

| Run | n | Median | p95 | Min | Max |
| --- | ---: | ---: | ---: | ---: | ---: |
| before dispatch | 60 | 1.3127 | 1.386 | 1.288 | 1.548 |
| before view | 60 | 1.1656 | 1.189 | 1.145 | 1.249 |
| after dispatch | 60 | 0.8879 | 0.905 | 0.875 | 0.919 |
| after view | 60 | 0.7534 | 0.764 | 0.743 | 0.773 |
