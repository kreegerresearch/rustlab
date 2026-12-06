---
title: Planar biped leg — FK and damped least-squares IK
order: 91
---

# Planar biped leg

A 2-DOF sagittal leg built from standard DH parameters. Forward kinematics
gives the foot pose; `ikine_dls` recovers joint angles from a foot target.

Quaternion and rotation helpers use MATLAB Robotics / Aerospace conventions:
scalar-first rows `[w x y z]`, default Euler sequence `"ZYX"`, and `rotx` /
`roty` / `rotz` in **degrees**.

## DH forward kinematics

Each row of `dh` is `[a, α, d, θ]` (radians). For a revolute joint,
`fkine_dh` replaces `θ` with the corresponding entry of `q`. The product is
`RotZ(θ)·TransZ(d)·TransX(a)·RotX(α)` — MATLAB `setFixedTransform(..., "dh")`.

```rustlab
L1 = 0.40;   # thigh (m)
L2 = 0.35;   # shank (m)
dh = [L1, 0, 0, 0;
      L2, 0, 0, 0];

q_stand = [pi/6; -pi/3];
[T, Ti] = fkine_dh(dh, q_stand);
foot = tform2trvec(T);
hip = [0, 0];
knee = tform2trvec(Ti(:, :, 1));

disp(sprintf("foot = [%.3f, %.3f] m", foot(1), foot(2)))
```

Draw the stick figure and a reachability arc at fixed knee bend.

```rustlab
ths = linspace(-pi/2, pi/2, 50);
xs = zeros(1, length(ths));
ys = zeros(1, length(ths));
for k = 1:length(ths)
    pk = tform2trvec(fkine_dh(dh, [ths(k); -pi/4]));
    xs(k) = pk(1);
    ys(k) = pk(2);
end

clf
hold on
plot([hip(1), knee(1), foot(1)], [hip(2), knee(2), foot(2)], "k-o")
plot(xs, ys, "b--")
hold off
axis("equal")
title("Sagittal leg pose")
xlabel("x (m)")
ylabel("y (m)")
grid on
legend("links", "q2=-pi/4 arc")
savefig("leg_pose.svg")
```

## Inverse kinematics

`ikine_dls(fk, target, q0)` uses central-difference Jacobians (`numjac`) and
a Levenberg–Marquardt step. A 4×4 FK return with a length-3 target uses
translation only.

```rustlab
target = [0.45; -0.25; 0];
fk = @(q) fkine_dh(dh, q);
[q_ik, ok, iters] = ikine_dls(fk, target, [0.2; -0.5], 0.05, 1e-9, 60);
if !ok
    error("ikine_dls did not converge");
end
p = tform2trvec(fkine_dh(dh, q_ik));
err = norm(p(:) - target);
disp(sprintf("IK: %g iters, |e|=%.2e, q=[%.3f; %.3f]", iters, err, q_ik(1), q_ik(2)))
if err > 1e-6
    error("IK missed the foot target");
end

[T2, Ti2] = fkine_dh(dh, q_ik);
knee2 = tform2trvec(Ti2(:, :, 1));
foot2 = tform2trvec(T2);

clf
hold on
plot([0, knee2(1), foot2(1)], [0, knee2(2), foot2(2)], "k-o")
plot(target(1), target(2), "rs")
hold off
axis("equal")
title("IK solution")
xlabel("x (m)")
ylabel("y (m)")
grid on
legend("solved pose", "target")
savefig("leg_ik.svg")
```

## Rotation check

`rotx(30)` matches the Phased Array Toolbox identity `R*R' = I`, `det(R) = 1`.

```rustlab
R = rotx(30);
if abs(det(R) - 1) > 1e-12 || norm(R * R' - eye(3), "fro") > 1e-12
    error("rotx identity failed");
end
q = eul2quat([0, pi/4, 0]);
if norm(quat2eul(q) - [0, pi/4, 0]) > 1e-12
    error("eul/quat round-trip failed");
end
disp("rotation checks ok")
```

Companion scripts: `examples/robotics/rotations.rlab`,
`examples/robotics/two_link_ik.rlab`.
