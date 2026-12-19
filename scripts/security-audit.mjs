// Auditoría de seguridad de dependencias.
//
// 1) npm audit  -> vulnerabilidades conocidas en las dependencias de JavaScript
// 2) OSV        -> vulnerabilidades conocidas en las dependencias de Rust (Cargo.lock)
//
// Uso: npm run security:audit
// Sale con codigo 1 si encuentra algo que revisar.

import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'

const root = process.cwd()
const lockPath = path.join(root, 'src-tauri', 'Cargo.lock')
const OSV_BATCH = 'https://api.osv.dev/v1/querybatch'

let problems = 0

function section(title) {
  console.log(`\n=== ${title} ===`)
}

// --- 1. Dependencias de JavaScript -------------------------------------------
section('npm audit')
try {
  const output = execFileSync('npm', ['audit', '--json', '--audit-level=moderate'], {
    encoding: 'utf8',
    cwd: root,
    maxBuffer: 32 * 1024 * 1024,
  })
  const report = JSON.parse(output)
  const meta = report.metadata?.vulnerabilities ?? {}
  const total = Object.values(meta).reduce((a, b) => a + (b ?? 0), 0)
  console.log(
    `  critical: ${meta.critical ?? 0} · high: ${meta.high ?? 0} · moderate: ${meta.moderate ?? 0} · low: ${meta.low ?? 0}`,
  )
  if (total > 0) {
    problems += total
    for (const [name, v] of Object.entries(report.vulnerabilities ?? {})) {
      console.log(`  - ${name} (${v.severity}): ${v.range}`)
    }
  } else {
    console.log('  sin vulnerabilidades')
  }
} catch (e) {
  // npm audit sale con codigo != 0 cuando hay hallazgos
  const output = e.stdout?.toString() ?? ''
  try {
    const report = JSON.parse(output)
    const meta = report.metadata?.vulnerabilities ?? {}
    const total = Object.values(meta).reduce((a, b) => a + (b ?? 0), 0)
    console.log(`  hallazgos: ${total}`)
    for (const [name, v] of Object.entries(report.vulnerabilities ?? {})) {
      console.log(`  - ${name} (${v.severity}): ${v.range}`)
    }
    problems += total
  } catch {
    console.error('  no se pudo leer el informe de npm audit:', e.message)
    problems += 1
  }
}

// --- 2. Dependencias de Rust --------------------------------------------------
section('OSV (crates.io)')
if (!fs.existsSync(lockPath)) {
  console.log('  no hay Cargo.lock que revisar')
} else {
  const lock = fs.readFileSync(lockPath, 'utf8')
  const packages = [...lock.matchAll(/\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)"/g)].map((m) => ({
    name: m[1],
    version: m[2],
  }))
  console.log(`  ${packages.length} paquetes en Cargo.lock`)

  const response = await fetch(OSV_BATCH, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      queries: packages.map((p) => ({ package: { name: p.name, ecosystem: 'crates.io' }, version: p.version })),
    }),
  })

  if (!response.ok) {
    console.error(`  OSV respondio ${response.status}`)
    problems += 1
  } else {
    const data = await response.json()
    let found = 0
    data.results.forEach((result, i) => {
      for (const vuln of result.vulns ?? []) {
        found += 1
        console.log(`  - [${vuln.id}] ${packages[i].name}@${packages[i].version}: ${vuln.summary ?? 'sin resumen'}`)
      }
    })
    console.log(found === 0 ? '  sin vulnerabilidades' : `  ${found} hallazgos`)
    problems += found
  }
}

section('Resultado')
if (problems === 0) {
  console.log('  todo limpio')
  process.exit(0)
} else {
  console.log(`  ${problems} hallazgos por revisar`)
  process.exit(1)
}