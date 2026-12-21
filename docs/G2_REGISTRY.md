# G2 context-aware equation registry

The compiled RULES array is the sole definition source. A Key contains a
one-based stable ID and version 1. Ordered role fields, an operation enum,
domain, output, provenance link and validation class describe each definition.
Registry initialization checks identities and independently computes output
dimensions from the operator and input exponents. The closed catalog offers
no dynamic replacement or expression execution. Duplicate keys and unknown
versions fail validation. A new algorithm or formula requires review and a
new version. Similar syntax carries no proof of mathematical equivalence.

## Typed fields

Dimensions use powers of mass, length and time. Information has a separate
dimension class. Positions, velocities, accelerations, forces and momenta
are three-vectors. Each state binds one object and one unit system. Imported
bindings check identity, units, semantic field, shape, dimension and range.
The typed put helper assumes the caller already uses the owning state and
the field's dimensions. Neither API converts unrelated records into a joint
object. G2 has only single-subject equations. No cross-object joins exist.

|ID|Field|Shape|M,L,T or class|Restriction|
|---:|---|---|---|---|
|0|Mass|scalar|1,0,0|positive|
|1|Radius|scalar|0,1,0|positive|
|2|Volume|scalar|0,3,0|positive|
|3|Density|scalar|1,-3,0|positive|
|4|Position|vector|0,1,0|finite|
|5|Velocity|vector|0,1,-1|finite|
|6|Speed|scalar|0,1,-1|nonnegative|
|7|Acceleration|vector|0,1,-2|finite|
|8|Momentum|vector|1,1,-1|finite|
|9|Force|vector|1,1,-2|finite|
|10|Energy (kinetic)|scalar|1,2,-2|nonnegative|
|11|Frequency|scalar|0,0,-1|positive|
|12|Wavelength|scalar|0,1,0|positive|
|13|WaveSpeed|scalar|0,1,-1|positive phase speed|
|14|SurfaceGravity|scalar|0,1,-2|positive magnitude|
|15|Confidence|scalar|information|0 through 1|

Every component must be finite. G0 SI and normalized length/mass scales
are identical. For time exponent t multiply by (source seconds / target
seconds)^t. G is in selected units. A G override changes the model input
while leaving the G0 unit scales fixed.

## Supplied relationships and assumptions

The provenance of this catalog is the G2 engineering specification §7 and
the G0 physical reference laws. These are supplied classical relationships,
tested with numerical fixtures. No new empirical discovery is asserted.
All require an explicitly classified classical environment. Motion rules
require the declared low-speed regime and inertial frame, with constant
positive mass wherever used. All roles have the same subject and frame.

### EQ1
Spherical volume V=4πr³/3. Euclidean sphere of positive radius.

### EQ2
Mean density ρ=m/V. The positive volume encloses the supplied mass.
No uniform material distribution is inferred.

### EQ3
Linear momentum p=mv. Vector velocity and scalar mass, motion conditions.

### EQ4
Velocity v=p/m. Classical momentum in the same frame, motion conditions.

### EQ5
Speed |v|. Euclidean norm in the declared motion frame. This magnitude
cannot recover vector direction.

### EQ6
Kinetic energy K=m(v·v)/2. Translational energy under motion conditions.

### EQ7
Kinetic energy K=(p·p)/(2m). Same assumptions as EQ6. The two expressions
can cross-check arithmetic but share a classical physical model.

### EQ8
Net force F=ma. Constant mass and inertial acceleration. No mass exchange.

### EQ9
Acceleration a=F/m. Net force in the same inertial frame, constant mass.

### EQ10
Surface gravity magnitude g=Gm/r². Known positive G, isolated spherical
source, Newtonian surface, no rotation or softening. Distinct from the
softened many-body kernel.

### EQ11
Wavelength λ=c_phase/f. Positive frequency and phase speed of the same
mode in a common medium and frame. Requires an explicit phase-wave assumption.
No propagation, interference or spectral simulation.
