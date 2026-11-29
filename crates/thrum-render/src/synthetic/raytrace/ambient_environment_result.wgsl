    let combined = ao * traced;
    let specular = clamp(pow(nov + combined, exp2(-16.0 * r - 1.0)) - 1.0 + combined, 0.0, 1.0);
    let occluded = diffuse*traced + min(ao, specular)*environment*ess;
    // The unoccluded query bounds every channel, including rounding at contact.
    return max(vec3(0.0), unoccluded - occluded);
}
