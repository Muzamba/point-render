import os

points = []
size = 512
step = 20.0 / 1024.0
y = -1.0  # Altura do piso

for i in range(-size, size):
    for j in range(-size, size):
        x = i * step
        z = j * step
        r, g, b = 100, 100, 100  # Cinza claro para destacar reflexos
        points.append((x, y, z, r, g, b))

os.makedirs("assets", exist_ok=True)
output_path = os.path.join("assets", "floor.ply")

with open(output_path, "w") as f:
    f.write("ply\n")
    f.write("format ascii 1.0\n")
    f.write(f"element vertex {len(points)}\n")
    f.write("property float x\n")
    f.write("property float y\n")
    f.write("property float z\n")
    f.write("property uchar red\n")
    f.write("property uchar green\n")
    f.write("property uchar blue\n")
    f.write("end_header\n")

    for p in points:
        f.write(f"{p[0]:.4f} {p[1]:.4f} {p[2]:.4f} {p[3]} {p[4]} {p[5]}\n")

print(f"Arquivo {output_path} criado")
