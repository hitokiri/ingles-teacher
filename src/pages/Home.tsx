import { MODULES, STATE_LABEL } from '../lib/modules'

/** Pantalla de inicio: mapa de modulos del proyecto. */
export default function Home() {
  return (
    <section aria-labelledby="modulos-titulo">
      <h2 id="modulos-titulo">Modulos</h2>
      <ul className="modules">
        {MODULES.map((m) => (
          <li key={m.id} className="module" data-testid={`module-${m.id}`}>
            <div className="module-head">
              <h3>{m.name}</h3>
              <span className="chip" data-state={m.state}>
                {STATE_LABEL[m.state]}
              </span>
            </div>
            <p>{m.description}</p>
          </li>
        ))}
      </ul>
    </section>
  )
}