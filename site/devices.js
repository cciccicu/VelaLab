// Public model and firmware catalog from velalab emulator presets --details --json.
// The first board and its first firmware are the default selections.
const deviceCatalog = [
  {
    name: "小米手环 9", screen: "192 × 490", shape: "narrow",
    boards: [
      { id: "n66", label: "标准版", versions: ["3.1.32", "3.1.35", "3.1.17"] },
      { id: "n66nfc", label: "NFC", versions: ["3.1.35", "3.1.32", "3.1.17"] },
      { id: "n66gl", label: "国际版", versions: ["2.3.98"] },
      { id: "n66gln", label: "GLN", versions: ["2.3.98"] },
      { id: "n66tc", label: "TC", versions: ["3.1.35", "3.1.32", "3.1.17"] },
    ]
  },
  {
    name: "小米手环 9 Pro", screen: "336 × 480", shape: "square",
    boards: [
      { id: "n67", label: "标准版", versions: ["3.1.190", "3.1.187", "3.1.175", "3.1.171"] },
      { id: "n67gl", label: "国际版", versions: ["2.1.59"], note: "固件初始化快应用界面时会崩溃重启，已禁用快应用启动命令。仍可查询、安装或卸载快应用" },
    ]
  },
  {
    name: "小米手环 10", screen: "212 × 520", shape: "narrow",
    boards: [
      { id: "o66", label: "标准版", versions: ["3.1.33", "3.1.28", "3.1.26", "3.1.23", "3.1.16"] },
      { id: "o66nfc", label: "NFC", versions: ["3.1.33", "3.1.28", "3.1.26", "3.1.23", "3.1.16"] },
      { id: "o66gl", label: "国际版", versions: ["3.2.7"] },
      { id: "o66gln", label: "GLN", versions: ["3.2.7"] },
      { id: "o66glt", label: "GLT", versions: ["3.2.7"] },
      { id: "o66glp", label: "GLP", versions: ["3.2.7"] },
      { id: "o66tc", label: "TC", versions: ["3.1.33", "3.1.28", "3.1.26", "3.1.23", "3.1.16"] },
      { id: "o66lj", label: "LJ", versions: ["3.1.33", "3.1.28", "3.1.26", "3.1.23", "3.1.16"] },
      { id: "o6610", label: "O6610", versions: ["3.1.33", "3.1.28", "3.1.26", "3.1.23", "3.1.16"] },
    ]
  },
  {
    name: "小米手环 10 Pro", screen: "336 × 480", shape: "square",
    boards: [
      { id: "p67", label: "标准版", versions: ["3.101.043", "4.103.060", "4.103.053", "3.101.036", "3.101.028", "3.101.021"] },
      { id: "p67gl", label: "国际版", versions: ["3.201.026", "3.201.016"], note: "固件未提供可用的快应用服务，无法查询、安装、卸载或启动快应用" },
      { id: "p67gln", label: "GLN", versions: ["3.201.026", "3.201.016"], note: "固件未提供可用的快应用服务，无法查询、安装、卸载或启动快应用" },
      { id: "p67glt", label: "GLT", versions: ["3.201.026", "3.201.016"], note: "固件未提供可用的快应用服务，无法查询、安装、卸载或启动快应用" },
      { id: "p67tc", label: "TC", versions: ["4.103.060", "4.103.053", "3.101.043", "3.101.036", "3.101.028", "3.101.021"] },
    ]
  },
  {
    name: "小米手环 11", screen: "212 × 520", shape: "narrow",
    boards: [
      { id: "q66", label: "标准版", versions: ["4.100.179", "4.100.211", "4.100.230", "4.100.215", "4.100.188", "4.100.177", "4.100.155", "4.100.139"] },
      { id: "q66nfc", label: "NFC", versions: ["4.100.211", "4.100.179", "4.100.230", "4.100.215", "4.100.188", "4.100.177", "4.100.155", "4.100.139"] },
      { id: "q66gl", label: "国际版", versions: ["4.200.086"] },
      { id: "q66gln", label: "GLN", versions: ["4.200.086"] },
      { id: "q66glt", label: "GLT", versions: ["4.200.086"] },
      { id: "q66glu", label: "GLU", versions: ["4.200.086"] },
      { id: "q66tc", label: "TC", versions: ["4.100.211", "4.100.179", "4.100.230", "4.100.215", "4.100.188", "4.100.177", "4.100.155", "4.100.139"] },
      { id: "q66ys", label: "YS", versions: ["4.100.230"] },
      { id: "q66u", label: "U", versions: ["4.100.211", "4.100.179", "4.100.230", "4.100.215", "4.100.188", "4.100.177", "4.100.155", "4.100.139"] },
    ]
  },
  {
    name: "小米 Watch S3", screen: "466 × 466", shape: "round",
    boards: [
      { id: "n62", label: "标准版", versions: ["4.8.0"] },
      { id: "n62lte", label: "eSIM", versions: ["4.7.0"] },
      { id: "n62w", label: "国际版", versions: ["2.6.0"], note: "固件未提供可用的快应用服务，无法查询、安装、卸载或启动快应用" },
      { id: "n62car", label: "SU7 限定版 (N62CAR)", versions: ["5.3.0"] },
      { id: "n62cg", label: "SU7 限定版 (N62CG)", versions: ["5.4.0"] },
    ]
  },
  {
    name: "小米 Watch S4", screen: "466 × 466", shape: "round",
    boards: [
      { id: "o62", label: "标准版", versions: ["3.201.79", "3.101.47"] },
      { id: "o62lte", label: "eSIM", versions: ["3.202.79", "3.102.47"] },
      { id: "o62gl", label: "国际版", versions: ["5.4.2"] },
      { id: "o62m", label: "15 周年版", versions: ["3.1.115"] },
    ]
  },
  {
    name: "小米 Watch S4 41mm", screen: "466 × 466", shape: "round",
    boards: [
      { id: "o63", label: "标准版", versions: ["3.100.032", "3.100.006"] },
      { id: "o63w", label: "国际版", versions: ["3.2.76"] },
    ]
  },
  {
    name: "小米 Watch S4 Sport", screen: "466 × 466", shape: "round",
    boards: [
      { id: "n62s", label: "标准版", versions: ["3.111.032"] },
    ]
  },
  {
    name: "小米 Watch S5 46mm", screen: "480 × 480", shape: "round",
    boards: [
      { id: "p62", label: "标准版", versions: ["4.103.055", "4.103.084", "3.101.044", "3.101.038", "3.102.036", "3.102.035"] },
      { id: "p62lte", label: "eSIM", versions: ["4.113.071", "4.113.084", "3.111.044", "3.111.038", "3.112.036", "3.112.035"] },
      { id: "p62g", label: "国际版", versions: ["3.222.007"] },
    ]
  },
  {
    name: "小米 Watch S5 41mm", screen: "466 × 466", shape: "round",
    boards: [
      { id: "q63", label: "标准版", versions: ["4.101.020", "4.101.038", "4.101.026"] },
      { id: "q63gl", label: "国际版", versions: ["4.201.050"], note: "第三方快应用可写入安装清单，但无法从原厂界面启动，卸载结果尚未确认" },
    ]
  },
  {
    name: "REDMI Watch 5", screen: "432 × 514", shape: "square",
    boards: [
      { id: "o65", label: "标准版", versions: ["3.100.105", "3.100.102", "3.100.096", "3.100.038"] },
      { id: "o65m", label: "eSIM", versions: ["3.110.078", "3.110.075", "3.110.029"] },
      { id: "o65w", label: "国际版", versions: ["2.2.111"], note: "固件未提供可用的快应用服务，无法查询、安装、卸载或启动快应用" },
    ]
  },
  {
    name: "REDMI Watch 6", screen: "432 × 514", shape: "square",
    boards: [
      { id: "p65", label: "标准版", versions: ["3.100.043", "3.100.039", "3.100.031", "3.100.023", "3.1.225", "3.1.221", "3.1.209"] },
      { id: "p65gl", label: "国际版", versions: ["3.200.085", "3.200.087"] },
      { id: "p65gln", label: "GLN", versions: ["3.200.087", "3.200.085"] },
    ]
  },
  {
    name: "REDMI Watch 7", screen: "432 × 514", shape: "square",
    boards: [
      { id: "q65", label: "标准版", versions: ["4.100.121", "4.100.133"] },
      { id: "q65gl", label: "国际版", versions: ["4.100.121", "4.100.133"] },
    ]
  },
]
